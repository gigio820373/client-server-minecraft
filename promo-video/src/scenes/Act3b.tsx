import React from "react";
import { interpolate } from "remotion";
import { C, FONT } from "../config/theme";
import { clamp, Dot, FeatureFrame, Panel, pop, rand, ramp, useLayout, useT, wobble } from "../components/core";
import { AppWindow, Icon, Phone, Tabs, Terminal } from "../components/visuals";

/* ---------- 1:21 live console, metrics and a diagnosed crash ---------- */

const LOG = [
  "[21:04:11 INFO]: Starting minecraft server version 1.21.11",
  "[21:04:11 INFO]: Loading properties",
  "[21:04:12 INFO]: Default game type: SURVIVAL",
  '[21:04:13 INFO]: Preparing level "world"',
  "[21:04:16 INFO]: Preparing spawn area: 100%",
  '[21:04:16 INFO]: Done (4.812s)! For help, type "help"',
  "[21:05:02 INFO]: Marco joined the game",
  "[21:05:09 INFO]: Giulia joined the game",
  "[21:05:31 INFO]: <Marco> chi porta il pane?",
  "[21:06:40 INFO]: Ale joined the game",
  "[21:07:12 INFO]: Sara joined the game",
];

export const Console: React.FC = () => {
  const { isV } = useLayout();
  const { s, f, fps } = useT();
  const W = isV ? 880 : 1120;
  const H = isV ? 1060 : 720;
  const crash = s > 3.7;
  const fixed = s > 5.3;
  const lines = [
    ...LOG.map((t, i) => ({ text: t, at: 0.1 + i * 0.3, color: t.includes("joined") ? C.moss : t.includes("<") ? C.sand : C.ink })),
    { text: "[21:41:58 ERROR]: java.lang.OutOfMemoryError: Java heap space", at: 3.7, color: C.rust },
    { text: "[21:41:58 ERROR]: Server crashed", at: 3.85, color: C.rust },
    ...(fixed ? [{ text: "[21:42:20 INFO]: Done (5.101s)! For help, type \"help\"", at: 6.0, color: C.moss }] : []),
  ];
  const t = s * 1.3;
  const metrics = [
    { k: "CPU", v: crash && !fixed ? "—" : `${Math.round(23 + wobble(t, 1) * 5)}%` },
    { k: "RAM", v: crash && !fixed ? "4,0 / 4 GB" : fixed ? "3,4 / 6 GB" : `${(3.1 + wobble(t, 2) * 0.2).toFixed(1).replace(".", ",")} / 4 GB` },
    { k: "MSPT", v: crash && !fixed ? "—" : `${(11.8 + wobble(t, 3) * 1.6).toFixed(1).replace(".", ",")} ms` },
    { k: "TPS", v: crash && !fixed ? "0" : "20,0" },
    { k: "Giocatori", v: `${Math.min(4, Math.max(0, Math.floor((s - 1.9) / 0.35)))}/10` },
  ];
  const card = pop(f, fps, 4.1, 13, 0.7);
  return (
    <FeatureFrame
      eyebrow="Monitoraggio"
      title="Tutto quello che succede. *In diretta.*"
      sub="Console, processore, memoria, tempo per tick e giocatori. Dopo un crash, la causa probabile e il pulsante per risolverla."
      box={{ h: [W, H], v: [W, H] }}
      wide
    >
      <AppWindow width={W} height={H} sidebar={false}>
        <Tabs tabs={isV ? ["Console", "Prestazioni", "Amici", "Backup"] : ["Console", "Prestazioni", "Amici", "Auto-Tuner", "Backup", "Aiutante", "Bot di prova", "File", "Mappa vera"]} active={0} />
        <div style={{ display: "flex", gap: 10, padding: "12px 18px", flexWrap: "wrap" }}>
          {metrics.map((m) => (
            <div key={m.k} style={{ flex: 1, minWidth: 130, background: C.slab, border: `1px solid ${crash && !fixed ? C.rust + "66" : C.edge}`, borderRadius: 10, padding: "10px 14px" }}>
              <div style={{ fontSize: 13, color: C.dim, letterSpacing: 1.5 }}>{m.k}</div>
              <div style={{ fontSize: 24, fontWeight: 700, fontVariantNumeric: "tabular-nums", color: crash && !fixed ? C.rust : C.ink }}>{m.v}</div>
            </div>
          ))}
        </div>
        <div style={{ padding: "0 18px", position: "relative" }}>
          <Terminal lines={lines} width={W - 36} height={H - (isV ? 260 : 200)} fontSize={isV ? 19 : 20} title="console" />
          <div
            style={{
              position: "absolute",
              left: 40,
              right: 40,
              bottom: 26,
              opacity: crash ? card : 0,
              transform: `translateY(${(1 - card) * 60}px)`,
            }}
          >
            <Panel glow={fixed ? C.moss : C.rust} style={{ padding: 20 }}>
              <div style={{ fontSize: 24, fontWeight: 800, color: fixed ? C.moss : C.rust }}>{fixed ? "Riavviato ✓" : "Il server ha finito la memoria"}</div>
              <div style={{ fontSize: 18, color: C.dim, marginTop: 6 }}>
                {fixed ? "Backup fatto prima della modifica · memoria a 6144 MB" : "Causa probabile: 4096 MB non bastano per 42 mod"}
              </div>
              {!fixed && (
                <div style={{ marginTop: 14, display: "inline-block", background: C.ember, color: C.deep, fontWeight: 700, padding: "10px 18px", borderRadius: 10, fontSize: 18, transform: `scale(${s > 5.0 && s < 5.25 ? 0.94 : 1})` }}>
                  Porta la memoria a 6144 MB
                </div>
              )}
            </Panel>
          </div>
        </div>
      </AppWindow>
    </FeatureFrame>
  );
};

/* ---------- 1:28 backups ---------- */

const SNAPS = [
  { when: "Lun 18:00", what: "automatico", size: "1,2 GB" },
  { when: "Mar 18:00", what: "automatico", size: "+38 MB" },
  { when: "Mer 21:30", what: "prima della mappa", size: "+12 MB" },
  { when: "Gio 22:10", what: "a mano: prima del drago", size: "+54 MB" },
  { when: "Ven 18:00", what: "automatico", size: "+41 MB" },
];

export const Backups: React.FC = () => {
  const { isV } = useLayout();
  const { s, f, fps } = useT();
  const W = isV ? 820 : 1120;
  const H = isV ? 1060 : 600;
  const restore = s > 3.6;
  const head = interpolate(s, [3.7, 4.5], [4, 3], clamp);
  const pos = (i: number) => (isV ? { x: 110, y: 70 + i * 200 } : { x: 70 + i * 245, y: 270 });
  const hp = (() => {
    const a = pos(Math.floor(head));
    const b = pos(Math.ceil(head));
    const t = head - Math.floor(head);
    return { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t };
  })();
  return (
    <FeatureFrame
      eyebrow="Backup"
      title="Torna indietro. *Sempre.*"
      sub="A mano o a intervalli, anche a server acceso. Salva solo i file cambiati. Prima di ogni modifica rischiosa ne fa uno da solo."
      box={{ h: [W, H], v: [W, H] }}
      tint={C.moss}
    >
      <div style={{ width: W, height: H, position: "relative", fontFamily: FONT.sans }}>
        <div
          style={{
            position: "absolute",
            left: isV ? pos(0).x - 2 : pos(0).x,
            top: isV ? pos(0).y : pos(0).y - 2,
            width: isV ? 4 : (pos(4).x - pos(0).x) * ramp(s, 0.2, 2.4),
            height: isV ? (pos(4).y - pos(0).y) * ramp(s, 0.2, 2.4) : 4,
            background: `linear-gradient(${isV ? "180deg" : "90deg"}, ${C.moss}, ${C.ember})`,
          }}
        />
        {SNAPS.map((sn, i) => {
          const p = pos(i);
          const k = pop(f, fps, 0.3 + i * 0.45);
          const picked = restore && i === 3;
          return (
            <div key={i} style={{ position: "absolute", left: p.x, top: p.y, opacity: k }}>
              <div style={{ position: "absolute", left: -14, top: -14, width: 28, height: 28, borderRadius: 28, background: picked ? C.ember : C.moss, boxShadow: `0 0 20px ${picked ? C.ember : C.moss}`, transform: `scale(${k})` }} />
              <div
                style={{
                  position: "absolute",
                  left: isV ? 40 : -115,
                  top: isV ? -50 : i % 2 ? 40 : -200,
                  width: isV ? 560 : 230,
                }}
              >
                <Panel glow={picked ? C.ember : undefined} style={{ padding: 16 }}>
                  <div style={{ fontSize: 18, color: C.dim }}>{sn.when}</div>
                  <div style={{ fontSize: 23, fontWeight: 700, marginTop: 4 }}>{sn.what}</div>
                  <div style={{ fontSize: 18, color: C.moss, marginTop: 6 }}>{sn.size}</div>
                </Panel>
              </div>
            </div>
          );
        })}
        <div style={{ position: "absolute", left: hp.x - 3, top: isV ? hp.y - 3 : hp.y - 60, width: isV ? 60 : 6, height: isV ? 6 : 120, background: C.ink, borderRadius: 4, boxShadow: `0 0 16px ${C.ink}`, marginLeft: isV ? -30 : 0 }} />
        <div
          style={{
            position: "absolute",
            right: isV ? 20 : 20,
            bottom: 0,
            display: "flex",
            alignItems: "center",
            gap: 12,
            padding: "14px 20px",
            borderRadius: 14,
            background: `${C.moss}1e`,
            border: `1px solid ${C.moss}`,
            color: C.moss,
            fontSize: 22,
            fontWeight: 700,
            opacity: ramp(s, 4.5, 4.8),
          }}
        >
          <Icon name="restore" size={28} color={C.moss} /> Ripristinato: prima del drago
        </div>
      </div>
    </FeatureFrame>
  );
};

/* ---------- 1:34 friends: LAN, far away, Bedrock ---------- */

export const Friends: React.FC = () => {
  const { isV } = useLayout();
  const { s } = useT();
  const W = isV ? 860 : 1100;
  const H = isV ? 1040 : 640;
  const center = { x: W / 2, y: isV ? H * 0.45 : H / 2 };
  const ways = [
    { icon: "wifi", title: "Stessa Wi-Fi", sub: "rete locale", ang: isV ? -90 : 180, color: C.moss },
    { icon: "globe", title: "Amici lontani", sub: "playit.gg", ang: isV ? 30 : -35, color: C.ember },
    { icon: "pad", title: "Telefono e console", sub: "Bedrock con Geyser", ang: isV ? 150 : 35, color: C.sand },
  ];
  const R = isV ? 360 : 400;
  const online = Math.min(6, Math.max(0, Math.floor((s - 1.2) / 0.55)));
  return (
    <FeatureFrame
      eyebrow="Gioca con gli amici"
      title="Da casa, *da lontano*, dal telefono."
      sub="Rete locale, playit.gg per chi è lontano e crossplay Bedrock con Geyser su Paper. Nessuna porta si apre senza il tuo consenso."
      box={{ h: [W, H], v: [W, H] }}
    >
      <div style={{ width: W, height: H, position: "relative", fontFamily: FONT.sans }}>
        <svg width={W} height={H} style={{ position: "absolute", inset: 0 }}>
          {ways.map((wy, i) => {
            const a = (wy.ang * Math.PI) / 180;
            const ex = center.x + Math.cos(a) * R;
            const ey = center.y + Math.sin(a) * R * (isV ? 1 : 0.7);
            const k = ramp(s, 0.3 + i * 0.3, 0.9 + i * 0.3);
            return <line key={i} x1={center.x} y1={center.y} x2={center.x + (ex - center.x) * k} y2={center.y + (ey - center.y) * k} stroke={wy.color} strokeWidth={3} strokeDasharray="8 10" strokeDashoffset={s * 50} />;
          })}
        </svg>
        {ways.map((wy, i) => {
          const a = (wy.ang * Math.PI) / 180;
          const ex = center.x + Math.cos(a) * R;
          const ey = center.y + Math.sin(a) * R * (isV ? 1 : 0.7);
          const k = ramp(s, 0.6 + i * 0.3, 1.0 + i * 0.3);
          // Players travelling to the server along this way.
          const players = [0, 1].map((j) => {
            const t = ((s - 1.2 - i * 0.35 - j * 1.1) / 1.3) % 10;
            if (t < 0 || t > 1) return null;
            const px = ex + (center.x - ex) * t;
            const py = ey + (center.y - ey) * t;
            const initials = ["MA", "GI", "AL", "SA", "LU", "FE"][i * 2 + j];
            return (
              <div key={j} style={{ position: "absolute", left: px - 22, top: py - 22, width: 44, height: 44, borderRadius: 12, background: wy.color, color: C.deep, fontWeight: 800, fontSize: 16, display: "flex", alignItems: "center", justifyContent: "center", boxShadow: `0 0 20px ${wy.color}` }}>
                {initials}
              </div>
            );
          });
          return (
            <React.Fragment key={wy.title}>
              {players}
              <div style={{ position: "absolute", left: ex - 150, top: ey - 60, width: 300, opacity: k, transform: `scale(${0.8 + k * 0.2})` }}>
                <Panel style={{ display: "flex", gap: 16, alignItems: "center", padding: 18 }}>
                  <Icon name={wy.icon} size={44} color={wy.color} />
                  <div>
                    <div style={{ fontSize: 22, fontWeight: 800 }}>{wy.title}</div>
                    <div style={{ fontSize: 17, color: C.dim }}>{wy.sub}</div>
                  </div>
                </Panel>
              </div>
            </React.Fragment>
          );
        })}
        <div style={{ position: "absolute", left: center.x - 120, top: center.y - 80, width: 240 }}>
          <Panel glow={C.ember} style={{ textAlign: "center", padding: 20 }}>
            <Icon name="cpu" size={48} />
            <div style={{ fontSize: 22, fontWeight: 800, marginTop: 6 }}>Il tuo PC</div>
            <div style={{ fontSize: 18, color: C.moss, marginTop: 4, display: "flex", gap: 8, justifyContent: "center", alignItems: "center" }}>
              <Dot color={C.moss} size={9} /> {online}/10 online
            </div>
          </Panel>
        </div>
      </div>
    </FeatureFrame>
  );
};

/* ---------- 1:40 in-game helper and test bots ---------- */

export const Helper: React.FC = () => {
  const { isV } = useLayout();
  const { s, f, fps } = useT();
  const W = isV ? 860 : 1120;
  const H = isV ? 1060 : 620;
  const menu = [
    { icon: "leaf", t: "Orto" },
    { icon: "axe", t: "Legna" },
    { icon: "cow", t: "Animali" },
    { icon: "shield", t: "Difesa" },
  ];
  const bots = Array.from({ length: 10 });
  const field = { w: isV ? 760 : 470, h: isV ? 300 : 330 };
  return (
    <FeatureFrame
      eyebrow="Aiutante e bot di prova"
      title="Un aiutante in partita. *Dieci bot* per il collaudo."
      sub="Con /bot ti aiuta con orto, legna, animali e difesa: regole fisse, non è un'intelligenza artificiale. I bot di prova controllano se il server regge."
      box={{ h: [W, H], v: [W, H] }}
      tint={C.moss}
    >
      <div style={{ width: W, height: H, display: "flex", flexDirection: isV ? "column" : "row", gap: 24 }}>
        <Panel title="In gioco" style={{ flex: 1, fontFamily: FONT.mono, fontSize: 20 }}>
          <div style={{ color: C.ink, opacity: ramp(s, 0.2, 0.4) }}>&gt; /bot</div>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12, margin: "16px 0" }}>
            {menu.map((m, i) => {
              const k = pop(f, fps, 0.6 + i * 0.15);
              const chosen = s > 2.0 && i === 0;
              return (
                <div key={m.t} style={{ display: "flex", gap: 12, alignItems: "center", padding: 14, borderRadius: 12, border: `1px solid ${chosen ? C.moss : C.edge}`, background: chosen ? `${C.moss}22` : C.ground, opacity: k, transform: `scale(${0.7 + 0.3 * k})`, fontFamily: FONT.sans, fontWeight: 700 }}>
                  <Icon name={m.icon} size={32} color={chosen ? C.moss : C.ember} /> {m.t}
                </div>
              );
            })}
          </div>
          <div style={{ color: C.moss, opacity: ramp(s, 2.3, 2.6) }}>[Aiutante] Vado a raccogliere le carote.</div>
          <div style={{ color: C.moss, opacity: ramp(s, 3.0, 3.3), marginTop: 6 }}>[Aiutante] Ho ripiantato 24 semi.</div>
        </Panel>
        <Panel title="Bot di prova" style={{ flex: 1 }}>
          <div style={{ position: "relative", width: field.w, height: field.h, borderRadius: 12, background: C.ground, border: `1px solid ${C.edge}`, overflow: "hidden" }}>
            {bots.map((_, i) => {
              const k = ramp(s, 1.0 + i * 0.12, 1.3 + i * 0.12);
              const x = (0.5 + 0.42 * Math.sin(s * (0.7 + rand(i) * 0.6) + i * 2.1)) * (field.w - 30);
              const y = (0.5 + 0.4 * Math.cos(s * (0.5 + rand(i + 5) * 0.7) + i * 1.3)) * (field.h - 30);
              return <div key={i} style={{ position: "absolute", left: x, top: y, width: 26, height: 26, borderRadius: 7, background: C.ember, opacity: k, boxShadow: `0 0 12px ${C.ember}`, fontSize: 12, fontWeight: 800, color: C.deep, display: "flex", alignItems: "center", justifyContent: "center", fontFamily: FONT.sans }}>{i + 1}</div>;
            })}
          </div>
          <div style={{ marginTop: 18, display: "flex", justifyContent: "space-between", alignItems: "center", fontSize: 21 }}>
            <span style={{ color: C.dim }}>10 giocatori finti</span>
            <span style={{ color: C.moss, fontWeight: 800, opacity: ramp(s, 3.6, 4) }}>MSPT 18 ms · regge ✓</span>
          </div>
        </Panel>
      </div>
    </FeatureFrame>
  );
};

/* ---------- 1:46.5 remote control, Telegram and Discord ---------- */

export const Remote: React.FC = () => {
  const { isV } = useLayout();
  const { s, f, fps } = useT();
  const W = isV ? 860 : 1120;
  const H = isV ? 1060 : 700;
  const on = s > 2.2;
  const players = on ? Math.min(3, Math.max(0, Math.floor((s - 2.8) / 0.4))) : 0;
  const chat = [
    { me: true, t: "/stato", at: 3.4 },
    { me: false, t: `Sopravvivenza: acceso · 3 giocatori · TPS 20,0`, at: 3.9 },
    { me: true, t: "/backup", at: 4.7 },
    { me: false, t: "Backup fatto ✓", at: 5.2 },
  ];
  const phoneW = isV ? 330 : 330;
  return (
    <FeatureFrame
      eyebrow="Telecomando · Telegram · Discord"
      title="Il server *in tasca*."
      sub="Dal telefono nella stessa Wi-Fi, con un codice. O da Telegram e Discord con il tuo bot. Il telecomando resta spento finché non lo attivi."
      box={{ h: [W, H], v: [W, H] }}
    >
      <div style={{ width: W, height: H, display: "flex", flexDirection: isV ? "column" : "row", gap: 40, alignItems: "center", justifyContent: "center", fontFamily: FONT.sans }}>
        <Phone width={phoneW} style={{ transform: `rotate(${isV ? 0 : -4}deg)` }}>
          <div style={{ padding: "54px 18px 18px" }}>
            <div style={{ fontSize: 24, fontWeight: 800, color: C.ember }}>Cairn</div>
            <div style={{ fontSize: 14, color: C.dim, marginBottom: 16 }}>Telecomando · casa</div>
            {[
              { n: "Sopravvivenza", st: on ? `acceso · ${players}/10` : "spento", main: true },
              { n: "Creativa", st: "spento", main: false },
            ].map((sv) => (
              <div key={sv.n} style={{ background: C.slab, border: `1px solid ${sv.main && on ? C.moss + "88" : C.edge}`, borderRadius: 14, padding: 14, marginBottom: 12 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 8, fontWeight: 700, fontSize: 17 }}>
                  <Dot color={sv.main && on ? C.moss : C.dim} size={9} /> {sv.n}
                </div>
                <div style={{ fontSize: 14, color: C.dim, margin: "4px 0 10px" }}>{sv.st}</div>
                {sv.main && (
                  <div style={{ textAlign: "center", padding: "9px 0", borderRadius: 10, fontWeight: 700, fontSize: 15, background: on ? C.edge : C.ember, color: on ? C.ink : C.deep, transform: `scale(${s > 1.9 && s < 2.2 ? 0.93 : 1})` }}>
                    {on ? "Ferma" : "Accendi"}
                  </div>
                )}
              </div>
            ))}
            <div style={{ fontSize: 12, color: C.dim, marginTop: 10, fontFamily: FONT.mono }}>codice K7QM-3XWD-P9TR-HV2N</div>
          </div>
        </Phone>
        <Panel title="Telegram e Discord" style={{ width: isV ? 760 : 560 }}>
          {chat.map((m, i) => {
            const k = pop(f, fps, m.at);
            return (
              <div key={i} style={{ display: "flex", justifyContent: m.me ? "flex-end" : "flex-start", marginBottom: 12, opacity: k, transform: `translateY(${(1 - k) * 20}px)` }}>
                <div style={{ maxWidth: "80%", padding: "12px 16px", borderRadius: 16, fontSize: 19, background: m.me ? C.ember : C.ground, color: m.me ? C.deep : C.ink, border: m.me ? undefined : `1px solid ${C.edge}`, fontFamily: m.me ? FONT.mono : FONT.sans, fontWeight: m.me ? 700 : 400 }}>
                  {m.t}
                </div>
              </div>
            );
          })}
          <div style={{ fontSize: 15, color: C.dim, marginTop: 8 }}>il bot lo crei tu · il token resta sul tuo computer</div>
        </Panel>
      </div>
    </FeatureFrame>
  );
};

