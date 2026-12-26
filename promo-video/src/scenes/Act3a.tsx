import React from "react";
import { AbsoluteFill, interpolate } from "remotion";
import { C, FONT } from "../config/theme";
import { Chip, clamp, Dot, EASE_IN_OUT, FeatureFrame, Kinetic, Panel, pop, ramp, useLayout, useT, wobble } from "../components/core";
import { CityMap, IsoCity } from "../components/city";
import { AppWindow, Bar, Icon, LineChart, Pointer } from "../components/visuals";

/* ---------- 0:35 composer ---------- */

const CORES = ["Vanilla", "Paper", "Purpur", "Folia", "Fabric", "Quilt", "Forge", "NeoForge"];

export const Composer: React.FC = () => {
  const { isV } = useLayout();
  const { s } = useT();
  const W = isV ? 900 : 1080;
  const H = isV ? 1000 : 800;
  // A highlight hops across the cores and lands on Paper.
  const hop = Math.floor(interpolate(s, [0.3, 1.2], [0, 9], clamp));
  const picked = s > 1.25 ? 1 : hop % CORES.length;
  const step = (at: number) => ramp(s, at, at + 0.35);
  const build = ramp(s, 3.9, 5.6, EASE_IN_OUT);
  const row = (label: string, at: number, children: React.ReactNode, ok?: string) => (
    <div style={{ opacity: 0.35 + step(at) * 0.65 }}>
      <Panel title={label} style={{ padding: 20 }} glow={step(at) > 0.5 && s < at + 0.9 ? C.ember : undefined}>
        {children}
      </Panel>
      {ok && (
        <div style={{ marginLeft: 22, borderLeft: `2px solid ${step(at + 0.25) > 0.5 ? C.moss : C.edge}`, padding: "8px 14px", color: C.moss, fontSize: 16, opacity: step(at + 0.25) }}>
          ✓ {ok}
        </div>
      )}
    </div>
  );
  return (
    <FeatureFrame
      eyebrow="Crea un server"
      title="Scegli. *Al resto* pensa Cairn."
      sub="Vanilla, Paper, Purpur, Folia, Fabric, Quilt, Forge e NeoForge. Java e server scaricati e controllati da soli."
      box={{ h: [1080, 800], v: [900, 1000] }}
    >
      <AppWindow
        width={W}
        height={H}
        sidebar={!isV}
        servers={s > 5.5 ? [{ name: "Sopravvivenza", info: "paper 1.21.11", on: true }] : []}
      >
        <div style={{ padding: 24, display: "flex", flexDirection: "column", gap: 4 }}>
          {row(
            "Core",
            0.2,
            <div style={{ display: "grid", gridTemplateColumns: `repeat(${isV ? 4 : 4}, 1fr)`, gap: 10 }}>
              {CORES.map((c, i) => (
                <Chip key={c} label={c} on={i === picked ? 1 : 0} style={{ fontSize: 17, padding: "10px 6px" }} />
              ))}
            </div>,
            "Paper: veloce, con i plugin",
          )}
          {row(
            "Versione",
            1.7,
            <div style={{ border: `1px solid ${C.edge}`, borderRadius: 10, padding: "12px 16px", fontSize: 19, background: C.ground }}>
              {s > 1.9 ? "1.21.11 · Java 21" : "Prima scegli il core"}
            </div>,
          )}
          {row(
            "Memoria",
            2.4,
            <div style={{ display: "flex", alignItems: "center", gap: 14, fontSize: 18 }}>
              <div style={{ border: `1px solid ${C.edge}`, borderRadius: 10, padding: "10px 16px", background: C.ground, width: 130 }}>6144</div>
              <span style={{ color: C.dim }}>MB · scelta automatica</span>
            </div>,
            "6144 MB su 16384 MB",
          )}
          {row(
            "Rete",
            3.0,
            <div style={{ display: "flex", alignItems: "center", gap: 14, fontSize: 18 }}>
              Porta
              <div style={{ border: `1px solid ${C.edge}`, borderRadius: 10, padding: "10px 16px", background: C.ground }}>25565</div>
            </div>,
            "solo questo computer",
          )}
          <div style={{ marginTop: 10, display: "flex", alignItems: "center", gap: 18 }}>
            <div style={{ background: s > 3.6 ? C.ember : C.edge, color: C.deep, fontWeight: 700, padding: "14px 28px", borderRadius: 12, fontSize: 19, boxShadow: s > 3.6 ? `0 0 30px ${C.ember}88` : undefined, transform: `scale(${s > 3.7 && s < 3.9 ? 0.95 : 1})` }}>
              Costruisci
            </div>
            <div style={{ flex: 1, opacity: build > 0 ? 1 : 0 }}>
              <Bar
                label={build < 0.4 ? "Scarico Java 21…" : build < 0.8 ? "server.jar · impronta SHA-256 controllata ✓" : "Pronto ✓"}
                value={build}
                width={isV ? 560 : 520}
                color={build >= 1 ? C.moss : C.ember}
              />
            </div>
          </div>
        </div>
      </AppWindow>
    </FeatureFrame>
  );
};

/* ---------- 0:41 architecture ---------- */

export const Architecture: React.FC = () => {
  const { isV } = useLayout();
  const { s } = useT();
  const closed = ramp(s, 2.6, 3.1);
  const W = isV ? 820 : 1160;
  const H = isV ? 1040 : 420;
  const NW = isV ? 460 : 350;
  const nodes = [
    { title: "App", lines: ["Windows · Mac", "Android · iPhone"], icon: "pad", color: C.ink },
    { title: "cairnd", lines: ["il motore, in Rust", "backup, tuning, download"], icon: "cpu", color: C.ember },
    { title: "shim + server", lines: ["un custode per server", "Java nella sua cartella"], icon: "box", color: C.moss },
  ];
  const pos = (i: number) => (isV ? { x: W / 2 - NW / 2, y: 30 + i * 350 } : { x: i * (NW + 55), y: H / 2 - 130 });
  const packet = (i: number, k: number) => {
    const a = pos(i);
    const b = pos(i + 1);
    const t = (s * 0.9 + k * 0.33) % 1;
    const ax = a.x + NW / 2;
    const ay = a.y + 130;
    const bx = b.x + NW / 2;
    const by = b.y + 130;
    return { x: ax + (bx - ax) * t, y: ay + (by - ay) * t };
  };
  return (
    <FeatureFrame
      eyebrow="Architettura"
      title="Il motore resta acceso. *Anche se chiudi l'app.*"
      sub="Le app parlano con cairnd, il motore in Rust, solo da questo computer. Ogni server ha il suo custode."
      box={{ h: [W, H], v: [W, H] }}
    >
      <div style={{ width: W, height: H, position: "relative", fontFamily: FONT.sans }}>
        <svg width={W} height={H} style={{ position: "absolute", inset: 0 }}>
          {[0, 1].map((i) => {
            const a = pos(i);
            const b = pos(i + 1);
            return (
              <line
                key={i}
                x1={a.x + NW / 2}
                y1={a.y + 130}
                x2={b.x + NW / 2}
                y2={b.y + 130}
                stroke={i === 0 && closed > 0.5 ? C.edge : C.ember}
                strokeWidth={3}
                strokeDasharray="10 10"
                strokeDashoffset={-s * 60}
              />
            );
          })}
        </svg>
        {[0, 1].map((i) =>
          [0, 1, 2].map((k) => {
            if (i === 0 && closed > 0.5) return null;
            const p = packet(i, k);
            return <div key={`${i}-${k}`} style={{ position: "absolute", left: p.x - 8, top: p.y - 8, width: 16, height: 16, borderRadius: 4, background: i ? C.moss : C.ember, boxShadow: `0 0 16px ${i ? C.moss : C.ember}` }} />;
          }),
        )}
        {nodes.map((n, i) => {
          const p = pos(i);
          const dim = i === 0 ? 1 - closed * 0.7 : 1;
          return (
            <div key={n.title} style={{ position: "absolute", left: p.x, top: p.y, width: NW, opacity: dim }}>
              <Panel glow={i > 0 && closed > 0.5 ? n.color : undefined} style={{ display: "flex", gap: 20, alignItems: "center", height: 260, boxSizing: "border-box" }}>
                <Icon name={n.icon} size={isV ? 64 : 52} color={n.color} />
                <div>
                  <div style={{ fontSize: isV ? 34 : 30, fontWeight: 800, color: n.color, fontFamily: i ? FONT.mono : FONT.sans }}>{n.title}</div>
                  {n.lines.map((l) => (
                    <div key={l} style={{ fontSize: isV ? 22 : 21, color: C.dim, marginTop: 6 }}>
                      {l}
                    </div>
                  ))}
                  {i === 0 && closed > 0.5 && <div style={{ fontSize: 18, color: C.sand, marginTop: 10 }}>app chiusa</div>}
                  {i === 2 && closed > 0.5 && (
                    <div style={{ fontSize: 18, color: C.moss, marginTop: 10, display: "flex", gap: 8, alignItems: "center" }}>
                      <Dot color={C.moss} size={10} pulse={(Math.sin(s * 6) + 1) / 2} /> server ancora acceso
                    </div>
                  )}
                </div>
              </Panel>
            </div>
          );
        })}
      </div>
    </FeatureFrame>
  );
};

/* ---------- 0:46 auto-tuner ---------- */

export const AutoTuner: React.FC = () => {
  const { isV } = useLayout();
  const { s, f, fps } = useT();
  const W = isV ? 860 : 1100;
  const H = isV ? 1060 : 520;
  const scan = ramp(s, 0.3, 2.0);
  const hw = [
    { icon: "cpu", label: "Processore", value: "8 core · 16 thread", v: 0.62 },
    { icon: "ram", label: "Memoria", value: "16 GB", v: 0.5 },
    { icon: "disk", label: "Disco", value: "SSD · 212 GB liberi", v: 0.4 },
  ];
  const locked = s > 4.4;
  const plan = [
    { k: "Memoria del server", v: "6144 MB" },
    { k: "Distanza visiva", v: locked ? "16" : "12", lock: true },
    { k: "Distanza di simulazione", v: "8" },
    { k: "Java", v: "21 · G1 ottimizzato" },
    { k: "Giocatori", v: "10" },
  ];
  return (
    <FeatureFrame
      eyebrow="Auto-Tuner"
      title="Decide lui. *Se vuoi, decidi tu.*"
      sub="Legge il computer e sceglie memoria, distanze e Java. Con il lucchetto un valore resta quello che hai scelto tu."
      box={{ h: [W, H], v: [W, H] }}
    >
      <div style={{ width: W, height: H, display: "flex", flexDirection: isV ? "column" : "row", gap: 26 }}>
        <Panel title="Il tuo computer" style={{ flex: 1, position: "relative", overflow: "hidden" }}>
          {hw.map((x, i) => (
            <div key={x.label} style={{ display: "flex", gap: 16, alignItems: "center", marginBottom: 26, opacity: ramp(s, 0.3 + i * 0.35, 0.6 + i * 0.35) }}>
              <Icon name={x.icon} size={40} />
              <Bar label={x.label} right={x.value} value={x.v * ramp(s, 0.4 + i * 0.35, 1.2 + i * 0.35)} width={isV ? 680 : 380} />
            </div>
          ))}
          <div style={{ position: "absolute", left: 0, right: 0, top: `${scan * 100}%`, height: 3, background: C.ember, boxShadow: `0 0 20px ${C.ember}`, opacity: scan < 1 ? 1 : 0 }} />
        </Panel>
        <Panel title="Il piano" style={{ flex: 1.15 }} glow={s > 2.2 ? C.moss : undefined}>
          {plan.map((p, i) => {
            const k = pop(f, fps, 2.2 + i * 0.25);
            const isLock = p.lock && locked;
            return (
              <div
                key={p.k}
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  padding: "13px 14px",
                  marginBottom: 8,
                  borderRadius: 10,
                  background: isLock ? `${C.ember}1e` : C.ground,
                  border: `1px solid ${isLock ? C.ember : C.edge}`,
                  opacity: k,
                  transform: `translateX(${(1 - k) * 40}px)`,
                  fontSize: 20,
                }}
              >
                <span style={{ color: C.dim }}>{p.k}</span>
                <span style={{ display: "flex", gap: 10, alignItems: "center", fontWeight: 700, color: isLock ? C.ember : C.ink }}>
                  {p.v}
                  {p.lock && (
                    <span style={{ opacity: locked ? 1 : 0.35, transform: `scale(${locked ? 1 + 0.3 * Math.max(0, 1 - (s - 4.4) * 4) : 1})` }}>
                      <Icon name="lock" size={24} color={locked ? C.ember : C.dim} />
                    </span>
                  )}
                </span>
              </div>
            );
          })}
          <div style={{ fontSize: 17, color: C.ember, opacity: ramp(s, 4.6, 5), marginTop: 6 }}>Distanza visiva: scelta tua, Cairn non la tocca.</div>
        </Panel>
      </div>
    </FeatureFrame>
  );
};

/* ---------- 0:53 governor ---------- */

export const Governor: React.FC = () => {
  const { isV } = useLayout();
  const { s } = useT();
  const W = isV ? 880 : 1080;
  const H = isV ? 900 : 640;
  const mspt = (x: number) => {
    const rise = interpolate(x, [0.15, 0.48], [0, 1], { ...clamp, easing: EASE_IN_OUT });
    const calm = interpolate(x, [0.55, 0.8], [0, 1], { ...clamp, easing: EASE_IN_OUT });
    return 18 + rise * 40 - calm * 30 + wobble(x * 30, 2) * 2.5;
  };
  const acted = s > 3.0;
  return (
    <FeatureFrame
      eyebrow="Governor"
      title="Si regola *mentre giochi*."
      sub="Se il server rallenta abbassa le distanze, poi le rialza. Lo accendi e lo spegni anche durante la partita."
      box={{ h: [W, H], v: [W, H] }}
      tint={C.moss}
    >
      <Panel style={{ width: W, height: H, boxSizing: "border-box", position: "relative" }}>
        <LineChart
          width={W - 52}
          height={H - 150}
          value={mspt}
          min={0}
          max={70}
          progress={ramp(s, 0.2, 5.6, (x) => x)}
          color={(v) => (v < 40 ? C.moss : v < 50 ? C.sand : C.rust)}
          label="TEMPO PER TICK"
          unit="ms"
          threshold={{ v: 50, label: "oltre 50 ms il gioco rallenta", color: C.rust }}
        />
        <div style={{ display: "flex", gap: 14, marginTop: 14, flexWrap: "wrap" }}>
          <div style={{ padding: "12px 18px", borderRadius: 12, border: `1px solid ${acted ? C.moss : C.edge}`, background: acted ? `${C.moss}1e` : C.ground, fontSize: 21, color: acted ? C.moss : C.dim, fontFamily: FONT.mono }}>
            distanze ora {acted ? "10/6" : "12/8"}
          </div>
          <div style={{ padding: "12px 18px", borderRadius: 12, border: `1px solid ${C.edge}`, background: C.ground, fontSize: 19, color: C.dim }}>
            attivabile anche in partita
          </div>
        </div>
      </Panel>
    </FeatureFrame>
  );
};

/* ---------- 0:59 modpack import ---------- */

const MODS = [
  { n: "create", side: "server", ok: true },
  { n: "sodium", side: "solo client", ok: false },
  { n: "lithium", side: "server", ok: true },
  { n: "iris", side: "solo client", ok: false },
  { n: "farmers-delight", side: "server", ok: true },
  { n: "xaeros-minimap", side: "solo client", ok: false },
  { n: "ferritecore", side: "server", ok: true },
];

export const Modpack: React.FC = () => {
  const { isV } = useLayout();
  const { s, f, fps } = useT();
  const W = isV ? 860 : 1080;
  const H = isV ? 1000 : 600;
  const drop = pop(f, fps, 0.3, 12, 0.8);
  return (
    <FeatureFrame
      eyebrow="Importa modpack"
      title="Le mod solo client vanno *da parte*."
      sub=".mrpack, CurseForge, Prism e MultiMC. Niente viene cancellato: puoi rimetterle quando vuoi."
      box={{ h: [W, H], v: [W, H] }}
    >
      <div style={{ width: W, height: H, display: "flex", flexDirection: "column", gap: 20 }}>
        <div style={{ transform: `translateY(${(1 - drop) * -200}px)`, opacity: drop }}>
          <Panel glow={C.ember} style={{ display: "flex", alignItems: "center", gap: 20, padding: 20 }}>
            <Icon name="box" size={52} />
            <div style={{ flex: 1 }}>
              <div style={{ fontSize: 26, fontWeight: 800 }}>Avventura-Tech.mrpack</div>
              <div style={{ fontSize: 18, color: C.dim }}>Fabric 1.21.1 · 42 mod</div>
            </div>
            <div style={{ fontSize: 18, color: C.moss, opacity: ramp(s, 4.6, 5) }}>✓ 39 sul server · 3 messe da parte</div>
          </Panel>
        </div>
        <Panel style={{ flex: 1, padding: 16 }}>
          {MODS.map((m, i) => {
            const at = 1.0 + i * 0.42;
            const k = ramp(s, at, at + 0.25);
            const checked = s > at + 0.3;
            return (
              <div
                key={m.n}
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  padding: "11px 16px",
                  marginBottom: 6,
                  borderRadius: 10,
                  background: checked && !m.ok ? `${C.sand}14` : C.ground,
                  border: `1px solid ${checked ? (m.ok ? C.moss + "55" : C.sand + "66") : C.edge}`,
                  opacity: k,
                  transform: `translateX(${checked && !m.ok ? 24 : 0}px)`,
                  fontSize: 20,
                }}
              >
                <span style={{ fontFamily: FONT.mono }}>{m.n}.jar</span>
                <span style={{ color: !checked ? C.dim : m.ok ? C.moss : C.sand }}>
                  {!checked ? "controllo…" : m.ok ? "✓ server" : "solo client → messa da parte"}
                </span>
              </div>
            );
          })}
        </Panel>
      </div>
    </FeatureFrame>
  );
};

/* ---------- 1:06.5 the silence before the map ---------- */

export const Silence: React.FC = () => {
  const { u, isV, safe, w } = useLayout();
  const { s } = useT();
  const ring = ramp(s, 1.0, 2.2);
  return (
    <AbsoluteFill style={{ background: "#070605", alignItems: "center", justifyContent: "center" }}>
      <div style={{ position: "absolute", width: 600 * u * ring, height: 600 * u * ring, borderRadius: "50%", border: `2px solid ${C.ember}`, opacity: (1 - ring) * 0.6 }} />
      <div style={{ padding: `0 ${isV ? safe.right : w * 0.12}px 0 ${isV ? safe.left : w * 0.12}px` }}>
        <Kinetic text="E se il tuo mondo" at={0.15} size={(isV ? 76 : 72) * u} weight={600} color={C.dim} align="center" stagger={0.1} />
        <Kinetic text="fosse *la tua città?*" at={1.05} size={(isV ? 104 : 100) * u} align="center" stagger={0.14} />
      </div>
    </AbsoluteFill>
  );
};

/* ---------- 1:09 real map with Arnis ---------- */

const STAGES = ["Scarico i dati della mappa", "Preparo strade ed edifici", "Costruisco la zona", "Salvo il mondo"];

export const Arnis: React.FC = () => {
  const { u, h, isV, safe } = useLayout();
  const { s, f, fps } = useT();
  const W = isV ? 880 : 1120;
  const H = isV ? 960 : 720;
  const mapW = W - 40;
  const mapH = isV ? 600 : 500;
  const phaseB = ramp(s, 6.2, 6.9, EASE_IN_OUT);
  const zoom = interpolate(s, [0.4, 2.0], [1, 1.7], { ...clamp, easing: EASE_IN_OUT });
  // The drag that draws the area, in screen units of the map box.
  const drag = ramp(s, 2.3, 3.4, EASE_IN_OUT);
  const a = { x: mapW * 0.28, y: mapH * 0.22 };
  const b = { x: mapW * (0.28 + 0.44 * drag), y: mapH * (0.22 + 0.5 * drag) };
  const pin = { x: mapW * 0.47, y: mapH * 0.46 };
  const pinK = pop(f, fps, 4.05, 9, 0.6);
  const tool = s < 2.1 ? 0 : s < 3.6 ? 1 : s < 4.3 ? 2 : 0;
  // Where the pointer goes, in map units; the button sits under the map, on the right.
  const btn = { x: mapW * 0.9, y: mapH + 34 };
  const ptr = (() => {
    if (s < 2.1) return { x: interpolate(s, [0, 2.1], [mapW * 0.6, a.x], clamp), y: interpolate(s, [0, 2.1], [mapH * 0.8, a.y], clamp) };
    if (s < 3.4) return b;
    if (s < 4.05) return { x: interpolate(s, [3.4, 4.0], [b.x, pin.x], clamp), y: interpolate(s, [3.4, 4.0], [b.y, pin.y], clamp) };
    return { x: interpolate(s, [4.1, 4.8], [pin.x, btn.x], clamp), y: interpolate(s, [4.1, 4.8], [pin.y, btn.y], clamp) };
  })();
  const query = "Via Roma, Torino".slice(0, Math.max(0, Math.floor((s - 0.4) * 18)));
  const stage = Math.floor(interpolate(s, [5.0, 6.2], [0, 4], clamp));
  return (
    <>
      <FeatureFrame
        eyebrow="Novità · Mappa vera con Arnis"
        title="La tua città. *Blocco per blocco.*"
        sub="Cerchi il posto, disegni la zona e scegli dove comparire. Arnis la trasforma nel mondo del tuo server."
        box={{ h: [W, H], v: [W, H] }}
        wide
        titleAt={0}
        footer={isV ? 70 * u : 0}
      >
        <div style={{ width: W, height: H, position: "relative" }}>
          <div style={{ position: "absolute", inset: 0, opacity: 1 - phaseB, transform: `scale(${1 - phaseB * 0.08})` }}>
            <AppWindow width={W} height={H} sidebar={false}>
              <div style={{ padding: 20, display: "flex", flexDirection: "column", gap: 12 }}>
                <div style={{ display: "flex", gap: 10, alignItems: "center" }}>
                  <div style={{ flex: 1, border: `1px solid ${s > 0.4 && s < 2 ? C.ember : C.edge}`, borderRadius: 10, padding: "11px 14px", fontSize: 18, background: C.slab, color: query ? C.ink : C.dim }}>
                    {query || "Cerca una città o una via"}
                  </div>
                  {["Muovi", "Disegna la zona", "Punto di partenza"].map((t, i) => (
                    <div key={t} style={{ padding: "11px 14px", borderRadius: 10, fontSize: 16, fontWeight: 600, background: i === tool ? C.ember : C.ground, color: i === tool ? C.deep : C.ink, border: `1px solid ${i === tool ? C.ember : C.edge}` }}>
                      {t}
                    </div>
                  ))}
                </div>
                <div style={{ position: "relative", width: mapW, height: mapH, borderRadius: 12, overflow: "hidden", border: `1px solid ${C.edge}` }}>
                  <CityMap width={mapW} height={mapH} zoom={zoom} cx={500} cy={330} />
                  {s > 2.3 && (
                    <div style={{ position: "absolute", left: a.x, top: a.y, width: b.x - a.x, height: b.y - a.y, border: `3px solid #e8590c`, background: "#e8590c22" }} />
                  )}
                  {pinK > 0.02 && (
                    <div style={{ position: "absolute", left: pin.x - 14, top: pin.y - 14 - (1 - pinK) * 60, width: 28, height: 28, borderRadius: 28, background: "#2f9e44", border: "4px solid #fff", boxShadow: "0 4px 12px #0008" }} />
                  )}
                  <div style={{ position: "absolute", right: 8, bottom: 6, fontSize: 12, color: "#555" }}>Mappa illustrativa</div>
                </div>
                <div style={{ display: "flex", alignItems: "center", gap: 16, fontSize: 18 }}>
                  <span style={{ color: C.dim, flex: 1, opacity: ramp(s, 3.3, 3.6) }}>Zona: 1,8 km² · Partenza: punto verde</span>
                  <div style={{ background: s > 4.9 ? C.ember : C.edge, color: C.deep, fontWeight: 700, padding: "13px 24px", borderRadius: 12, boxShadow: s > 4.9 ? `0 0 30px ${C.ember}88` : undefined, transform: `scale(${s > 4.85 && s < 5.05 ? 0.94 : 1})` }}>
                    Crea la mappa
                  </div>
                </div>
                <div style={{ display: "flex", gap: 10, flexWrap: "wrap", opacity: ramp(s, 5.0, 5.2) }}>
                  {STAGES.map((st, i) => (
                    <div key={st} style={{ fontSize: 15, padding: "7px 12px", borderRadius: 8, border: `1px solid ${i < stage ? C.moss : C.edge}`, color: i < stage ? C.moss : C.dim }}>
                      {i < stage ? "✓ " : ""}
                      {st}
                    </div>
                  ))}
                </div>
              </div>
              <Pointer x={ptr.x + 20} y={ptr.y + 76} down={(s > 2.3 && s < 3.4) || (s > 4.0 && s < 4.15) || (s > 4.85 && s < 5.05)} />
            </AppWindow>
          </div>
          {phaseB > 0 && (
            <div style={{ position: "absolute", inset: 0, opacity: phaseB, display: "flex", alignItems: "center", justifyContent: "center" }}>
              <div style={{ position: "absolute", inset: 0, borderRadius: 24, background: `radial-gradient(circle at 50% 55%, ${C.ember}22, transparent 65%)` }} />
              <div style={{ transform: `scale(${interpolate(s, [6.4, 12], [0.95, 1.12], clamp)})` }}>
                <IsoCity size={isV ? 860 : 880} frame={f} fps={fps} start={6.5 * fps} />
              </div>
              <div style={{ position: "absolute", left: "50%", top: isV ? "40%" : "36%", transform: "translate(-50%, -100%)", textAlign: "center", opacity: ramp(s, 8.4, 8.9) }}>
                <div style={{ fontFamily: FONT.sans, fontWeight: 700, fontSize: 26, color: C.ink, background: "#2f9e44", borderRadius: 12, padding: "8px 16px", boxShadow: "0 0 30px #2f9e4499" }}>Comparirai qui</div>
                <div style={{ width: 4, height: 120, margin: "0 auto", background: "linear-gradient(#2f9e44, transparent)" }} />
              </div>
              <div style={{ position: "absolute", left: 0, right: 0, bottom: 4, display: "flex", gap: 12, justifyContent: "center", flexWrap: "wrap" }}>
                {["fino a 25.000 km²", "puoi rifarla quando vuoi", "il mondo di prima resta da parte"].map((t, i) => (
                  <div key={t} style={{ opacity: ramp(s, 9.2 + i * 0.35, 9.5 + i * 0.35), fontFamily: FONT.sans, fontSize: 21, color: C.ink, padding: "9px 16px", borderRadius: 12, border: `1px solid ${C.ember}66`, background: `${C.deep}cc` }}>
                    {t}
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      </FeatureFrame>
      <div
        style={{
          position: "absolute",
          left: safe.left,
          right: safe.right,
          bottom: isV ? safe.bottom + 8 * u : h * 0.035,
          fontFamily: FONT.sans,
          fontSize: (isV ? 21 : 18) * u,
          color: C.dim,
          textAlign: isV ? "left" : "right",
          opacity: ramp(s, 0.8, 1.4),
        }}
      >
        Mondi generati con Arnis di Louis Erbkamm (louis-e) e collaboratori · Dati © OpenStreetMap contributors
      </div>
    </>
  );
};
