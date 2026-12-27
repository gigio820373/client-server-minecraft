//! What can be set in Arnis 3.6.0, in the words shown to the user. Every
//! interface draws its controls from this list, and nothing outside it ever
//! reaches the command line.

use anyhow::{ensure, Context, Result};
use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Kind {
    /// Passed as `--key=true` or `--key=false`.
    Switch {
        default: bool,
    },
    /// Off unless given; takes no value.
    Flag,
    /// On unless given: `key` is the option that switches it off.
    Without,
    Int {
        min: i64,
        max: i64,
        step: i64,
        default: i64,
    },
    Number {
        min: f64,
        max: f64,
        default: f64,
    },
    /// Pairs of value and Italian name; the first one is the default.
    Choice {
        values: &'static [(&'static str, &'static str)],
    },
    /// `name=percent` for some of these names.
    Shares {
        names: &'static [(&'static str, &'static str)],
    },
    /// Any whole number from 0 up; absent by default.
    Seed,
    File,
    Folder,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InProject {
    /// Each area of a One World project may choose.
    Free,
    /// Decided by the first area for the whole project.
    Fixed,
    /// Arnis refuses it there.
    No,
}

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct Setting {
    pub key: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub kind: Kind,
    /// Shown only in the advanced view.
    pub advanced: bool,
    pub in_project: InProject,
}

const fn simple(
    key: &'static str,
    group: &'static str,
    label: &'static str,
    hint: &'static str,
    kind: Kind,
) -> Setting {
    Setting { key, group, label, hint, kind, advanced: false, in_project: InProject::Free }
}

impl Setting {
    const fn advanced(self) -> Self {
        Self { advanced: true, ..self }
    }
    const fn fixed(self) -> Self {
        Self { in_project: InProject::Fixed, ..self }
    }
    const fn alone(self) -> Self {
        Self { in_project: InProject::No, ..self }
    }
}

const OFF: Kind = Kind::Flag;
const ON: Kind = Kind::Switch { default: true };
const NO: Kind = Kind::Switch { default: false };

use Kind::{Choice, Int, Number, Shares};

pub const SETTINGS: &[Setting] = &[
    // Mode
    simple(
        "mode",
        "Modalità",
        "Cosa creare",
        "",
        Choice {
            values: &[
                ("geo-terrain", "Tutto, sul terreno vero"),
                ("geo-only", "Tutto, su terreno piatto"),
                ("terrain-only", "Solo natura e terreno"),
                ("blueprint", "Blueprint: edifici solo disegnati a terra"),
            ],
        },
    )
    .fixed(),
    simple("winter", "Modalità", "Inverno", "Neve su terra, tetti e alberi, acqua ghiacciata.", NO),
    simple(
        "post-apocalyptic",
        "Modalità",
        "Post-apocalittico",
        "Edifici crollati e strade invase dalla natura.",
        NO,
    ),
    simple(
        "christmas",
        "Modalità",
        "Mercatini e luci di Natale",
        "",
        Choice { values: &[("off", "No"), ("on", "Sì"), ("auto", "Solo dal 20 novembre al 6 gennaio")] },
    ),
    simple(
        "body",
        "Modalità",
        "Pianeta",
        "Luna e Marte hanno solo il terreno, a scala ridotta.",
        Choice { values: &[("earth", "Terra"), ("moon", "Luna"), ("mars", "Marte")] },
    )
    .advanced()
    .alone(),
    simple("body-gravity", "Modalità", "Gravità ridotta", "Solo su Luna e Marte.", OFF).advanced().alone(),
    // Terrain
    simple(
        "scale",
        "Terreno",
        "Scala",
        "Blocchi per metro: 1 è la grandezza vera. Sotto 0,3 restano solo terreno e acqua.",
        Number { min: 0.05, max: 4.0, default: 1.0 },
    )
    .fixed(),
    simple(
        "height-multiplier",
        "Terreno",
        "Altezza dei rilievi",
        "2 raddoppia le colline, 0,5 le dimezza.",
        Number { min: 0.1, max: 10.0, default: 1.0 },
    )
    .fixed(),
    simple(
        "ground-level",
        "Terreno",
        "Livello del suolo",
        "La coordinata Y del punto più basso.",
        Int { min: -62, max: 250, step: 1, default: -62 },
    )
    .advanced()
    .fixed(),
    simple(
        "vanilla-height",
        "Terreno",
        "Altezza normale di Minecraft",
        "Comprime le montagne invece di alzare il limite del mondo.",
        OFF,
    )
    .advanced()
    .fixed(),
    simple(
        "flood-level",
        "Terreno",
        "Allagamento",
        "Di quanti metri sale l'acqua di fiumi, laghi e mare.",
        Number { min: 0.0, max: 100.0, default: 0.0 },
    )
    .advanced(),
    simple(
        "fillground",
        "Terreno",
        "Sottosuolo pieno",
        "Pietra sotto la superficie, invece del vuoto. Mondo più pesante.",
        OFF,
    ),
    simple(
        "rotation",
        "Terreno",
        "Rotazione",
        "In gradi, in senso orario.",
        Number { min: -90.0, max: 90.0, default: 0.0 },
    )
    .advanced()
    .alone(),
    simple(
        "align-to-streets",
        "Terreno",
        "Allinea alle strade",
        "Gira il mondo perché gli edifici seguano i blocchi.",
        OFF,
    )
    .advanced()
    .alone(),
    simple(
        "world-type",
        "Terreno",
        "Attorno alla zona",
        "",
        Choice { values: &[("void", "Vuoto"), ("flat", "Pianura d'erba")] },
    )
    .advanced()
    .fixed(),
    simple(
        "river-bed",
        "Terreno",
        "Letto dei fiumi",
        "",
        Choice { values: &[("off", "Piatto"), ("v1", "Scavato, con sabbia e ghiaia")] },
    )
    .advanced(),
    simple(
        "surface-patches",
        "Terreno",
        "Superfici a chiazze",
        "Asfalto e pietra a zone invece che a puntini.",
        OFF,
    )
    .advanced(),
    simple(
        "climate-mode",
        "Terreno",
        "Clima",
        "Sperimentale.",
        Choice {
            values: &[("origin", "Uno solo, quello del centro"), ("per-position", "Cambia lungo la zona")],
        },
    )
    .advanced(),
    simple(
        "aws-only-elevation",
        "Terreno",
        "Solo altitudine AWS",
        "Dati meno precisi, utili se gli altri non rispondono.",
        OFF,
    )
    .advanced()
    .fixed(),
    // Caves
    simple("caves", "Grotte", "Grotte", "Scava grotte con minerali. Riempie anche il sottosuolo.", OFF),
    simple(
        "cave-style",
        "Grotte",
        "Tipo di grotte",
        "",
        Choice {
            values: &[
                ("all-mix", "Miste"),
                ("vanilla", "Come in Minecraft"),
                ("more-vanilla", "Poche a tema"),
                ("more-mix", "Quasi tutte a tema"),
            ],
        },
    )
    .advanced(),
    simple(
        "cave-ores",
        "Grotte",
        "Minerali",
        "",
        Choice { values: &[("normal", "Normali"), ("more", "Il doppio")] },
    )
    .advanced(),
    simple(
        "cave-biomes",
        "Grotte",
        "Quantità per tema",
        "100 è il normale, 0 toglie il tema.",
        Shares {
            names: &[
                ("lush", "Rigogliose"),
                ("dripstone", "Speleotemi"),
                ("deepdark", "Oscurità profonda"),
                ("mushroom", "Funghi"),
                ("ice", "Ghiaccio"),
                ("amethyst", "Ametista"),
                ("volcanic", "Vulcaniche"),
                ("coral", "Corallo"),
            ],
        },
    )
    .advanced(),
    simple("cave-seed", "Grotte", "Seed delle grotte", "", Kind::Seed).advanced().fixed(),
    simple("cave-asset-pack", "Grotte", "Formazioni personali", "Cartella con cave_pack.json.", Kind::Folder)
        .advanced(),
    // Buildings
    simple("no-buildings", "Edifici", "Edifici", "", Kind::Without),
    simple("interior", "Edifici", "Interni", "Stanze e arredi. Più lento.", NO),
    simple(
        "building-facades",
        "Edifici",
        "Facciate con immagini",
        "Immagini pronte, scelte in base al tipo di edificio. Da Minecraft 1.21.4.",
        OFF,
    ),
    simple(
        "mapillary-facades",
        "Edifici",
        "Facciate da fotografie",
        "Dalle foto stradali di Mapillary. Serve un tuo token gratuito.",
        NO,
    )
    .advanced(),
    simple(
        "mapillary-facade-mode",
        "Edifici",
        "Fotografie come",
        "",
        Choice { values: &[("photos", "Immagini sui muri"), ("blocks", "Blocchi dei colori giusti")] },
    )
    .advanced(),
    simple(
        "facade-detail",
        "Edifici",
        "Nitidezza delle facciate",
        "Alta richiede una scheda grafica moderna a chi gioca.",
        Choice { values: &[("standard", "Normale"), ("high", "Alta")] },
    )
    .advanced(),
    simple(
        "facade-px",
        "Edifici",
        "Pixel per blocco",
        "",
        Choice { values: &[("16", "16"), ("4", "4"), ("8", "8"), ("32", "32")] },
    )
    .advanced(),
    simple(
        "overture",
        "Edifici",
        "Edifici mancanti da Overture Maps",
        "Aggiunge quelli che OpenStreetMap non ha. Può sbagliare.",
        ON,
    ),
    simple("loot-table", "Edifici", "Contenuto delle casse", "File JSON, solo con gli interni.", Kind::File)
        .advanced(),
    simple(
        "building-values",
        "Edifici",
        "Dati sugli edifici",
        "File JSON con piani, muri e tetti. Sperimentale.",
        Kind::File,
    )
    .advanced(),
    // Infrastructure
    simple(
        "road-detail",
        "Strade e città",
        "Dettaglio delle strade",
        "",
        Choice { values: &[("max", "Massimo"), ("clean", "Pulito"), ("compact", "Essenziale")] },
    ),
    simple("lowered-streets", "Strade e città", "Marciapiedi rialzati", "", ON).advanced(),
    simple(
        "signage",
        "Strade e città",
        "Cartelli",
        "",
        Choice {
            values: &[
                ("basic", "Strade e fermate"),
                ("none", "Nessuno"),
                ("full", "Anche negozi e numeri civici"),
            ],
        },
    ),
    simple("no-3d", "Strade e città", "Oggetti e modelli 3D", "Auto, gru, barche, monumenti.", Kind::Without),
    // Nature
    simple(
        "max-tree-size",
        "Natura",
        "Alberi più grandi",
        "",
        Choice {
            values: &[
                ("giant", "Giganti"),
                ("tall", "Alti"),
                ("big", "Grandi"),
                ("medium", "Medi"),
                ("small", "Piccoli"),
            ],
        },
    ),
    simple("legacy-trees", "Natura", "Alberi semplici", "Più leggeri e tutti simili.", OFF).advanced(),
    simple(
        "canopy-height",
        "Natura",
        "Alberi dove ci sono davvero",
        "Usa la mappa mondiale delle chiome.",
        ON,
    ),
    simple(
        "tree-realm",
        "Natura",
        "Specie di alberi",
        "",
        Choice {
            values: &[
                ("auto", "Quelle del posto"),
                ("eur", "Europa"),
                ("ena", "America orientale"),
                ("wna", "America occidentale"),
                ("fl", "Florida"),
                ("sam", "Sud America"),
                ("afr", "Africa"),
                ("asn", "Asia"),
                ("ind", "India"),
                ("aus", "Australia"),
                ("vanilla-plus", "Solo quelle di Minecraft"),
            ],
        },
    )
    .advanced(),
    simple(
        "tree-size-weights",
        "Natura",
        "Frequenza delle dimensioni",
        "100 è il normale, 0 toglie la dimensione.",
        Shares {
            names: &[
                ("small", "Piccoli"),
                ("medium", "Medi"),
                ("big", "Grandi"),
                ("tall", "Alti"),
                ("giant", "Giganti"),
            ],
        },
    )
    .advanced(),
    simple(
        "tree-pack-dir",
        "Natura",
        "Alberi personali",
        "Cartella di schemi .schem ordinata come quella di Arnis.",
        Kind::Folder,
    )
    .advanced(),
    simple(
        "fields",
        "Natura",
        "Campi coltivati",
        "",
        Choice {
            values: &[
                ("patchwork", "A riquadri"),
                ("classic", "Colture mescolate"),
                ("smallholding", "Strisce sottili"),
                ("prairie", "Grandi distese"),
            ],
        },
    ),
    simple("rocks", "Natura", "Rocce sparse", "", ON).advanced(),
    simple("bushes", "Natura", "Cespugli sparsi", "", ON).advanced(),
    // Laser data
    simple(
        "lidar",
        "Misure laser",
        "Dati LiDAR e foto aeree",
        "Solo in alcuni paesi e sotto 25 km². Scarica da 50 a 330 MB per km².",
        NO,
    ),
    simple("garden-detail", "Misure laser", "Giardini", "", ON).advanced(),
    simple("measured-trees", "Misure laser", "Alberi misurati", "", ON).advanced(),
    simple("measured-heights", "Misure laser", "Altezze misurate", "", ON).advanced(),
    simple("measured-roofs", "Misure laser", "Tetti misurati", "", ON).advanced(),
    simple(
        "lidar-max-mb",
        "Misure laser",
        "Scaricamento massimo (MB)",
        "Oltre questo limite si continua senza.",
        Int { min: 50, max: 20000, step: 50, default: 1000 },
    )
    .advanced(),
    // Life
    simple(
        "moving-vehicles",
        "Vita e giochi",
        "Veicoli in movimento",
        "Auto, treni e aerei su cui si può salire.",
        OFF,
    )
    .alone(),
    simple(
        "police-chase",
        "Vita e giochi",
        "Inseguimenti della polizia",
        "Servono i veicoli in movimento.",
        OFF,
    )
    .alone(),
    simple("traffic-lights", "Vita e giochi", "Semafori funzionanti", "", OFF).alone(),
    simple("pedestrians", "Vita e giochi", "Pedoni", "", OFF).alone(),
    simple(
        "discoveries",
        "Vita e giochi",
        "Luoghi da scoprire",
        "Un progresso per ogni monumento, museo e parco.",
        OFF,
    )
    .alone(),
    simple(
        "pause-menu",
        "Vita e giochi",
        "Menu di viaggio",
        "Un pulsante nel menu di pausa, da Minecraft 1.21.6.",
        OFF,
    )
    .advanced()
    .alone(),
    simple(
        "zombie-outbreak",
        "Vita e giochi",
        "Invasione di zombi",
        "Cinque notti di ondate, in sopravvivenza. Da Minecraft 1.21.6.",
        OFF,
    )
    .alone(),
    simple(
        "disasters",
        "Vita e giochi",
        "Disastri",
        "Meteore, tornado, terremoti. Da Minecraft 1.21.6.",
        OFF,
    )
    .alone(),
    simple(
        "mob-spawning",
        "Vita e giochi",
        "Creature",
        "",
        Choice { values: &[("off", "Nessuna"), ("animals", "Solo animali"), ("all", "Anche mostri")] },
    ),
    simple(
        "gamemode",
        "Vita e giochi",
        "Modalità di gioco",
        "",
        Choice {
            values: &[("creative", "Creativa"), ("survival", "Sopravvivenza"), ("spectator", "Spettatore")],
        },
    ),
    simple(
        "world-time",
        "Vita e giochi",
        "Ora di partenza",
        "0 alba, 6000 mezzogiorno, 18000 mezzanotte.",
        Int { min: 0, max: 23999, step: 500, default: 6000 },
    )
    .advanced(),
    simple("map-item", "Vita e giochi", "Mappa nell'inventario", "", ON).advanced(),
    // Output
    simple(
        "mc-version",
        "Mondo",
        "Versione più vecchia che lo apre",
        "",
        Choice { values: &[("1.21.4", "1.21.4"), ("1.21.1", "1.21.1"), ("1.20.1", "1.20.1")] },
    )
    .advanced()
    .alone(),
    simple(
        "seed",
        "Mondo",
        "Seed della varietà",
        "Cambia alberi, rocce ed edifici della stessa zona.",
        Kind::Seed,
    )
    .advanced()
    .fixed(),
    simple("world-border", "Mondo", "Confine attorno alla zona", "", OFF),
    simple("bake-lighting", "Mondo", "Luce già calcolata", "Più lento da creare.", OFF).advanced(),
    simple("dh-lod", "Mondo", "Orizzonte per Distant Horizons", "Per chi gioca con questa mod.", OFF)
        .advanced(),
    simple("voxy-lod", "Mondo", "Orizzonte per Voxy", "Per chi gioca con questa mod.", OFF).advanced(),
    simple(
        "threads",
        "Mondo",
        "Thread del processore",
        "Meno thread lasciano il computer più libero. 0 sceglie Arnis.",
        Int { min: 0, max: 256, step: 1, default: 0 },
    )
    .advanced(),
    simple(
        "no-tile-archive",
        "Mondo",
        "Dati diretti da OpenStreetMap",
        "Più recenti ma più lenti: solo per zone piccole.",
        OFF,
    )
    .advanced(),
];

/// Ready-made choices. Everything not named keeps its default.
///
/// Name, explanation, and settings with their values as JSON.
type Profile = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

pub const PROFILES: &[Profile] = &[
    (
        "Città completa",
        "Interni, facciate, cartelli e semafori.",
        &[
            ("interior", "true"),
            ("building-facades", "true"),
            ("signage", "\"full\""),
            ("no-buildings", "true"),
        ],
    ),
    (
        "Natura",
        "Montagne, boschi e acqua, senza città.",
        &[("mode", "\"terrain-only\""), ("mob-spawning", "\"animals\""), ("fillground", "true")],
    ),
    ("Inverno", "Tutto sotto la neve.", &[("winter", "true")]),
    (
        "Post-apocalittico",
        "Rovine da esplorare, con i mostri.",
        &[("post-apocalyptic", "true"), ("mob-spawning", "\"all\""), ("gamemode", "\"survival\"")],
    ),
    ("Blueprint", "Le piante degli edifici, da costruire a mano.", &[("mode", "\"blueprint\"")]),
    (
        "Sopravvivenza",
        "Grotte, minerali e creature.",
        &[("caves", "true"), ("mob-spawning", "\"all\""), ("gamemode", "\"survival\"")],
    ),
    (
        "Leggero",
        "Per computer meno potenti.",
        &[
            ("no-3d", "false"),
            ("legacy-trees", "true"),
            ("road-detail", "\"compact\""),
            ("signage", "\"none\""),
        ],
    ),
];

fn setting(key: &str) -> Option<&'static Setting> {
    SETTINGS.iter().find(|s| s.key == key)
}

fn boolean(value: &Value) -> Result<bool> {
    value.as_bool().context("serve sì o no")
}

/// One value as Arnis wants it. `None` when it is the default anyway.
fn argument(key: &str, kind: Kind, value: &Value) -> Result<Option<String>> {
    Ok(match kind {
        Kind::Switch { default } => {
            let on = boolean(value)?;
            (on != default).then(|| format!("--{key}={on}"))
        }
        Kind::Flag => boolean(value)?.then(|| format!("--{key}")),
        Kind::Without => (!boolean(value)?).then(|| format!("--{key}")),
        Kind::Int { min, max, default, .. } => {
            let n = value.as_i64().context("serve un numero intero")?;
            ensure!((min..=max).contains(&n), "deve stare fra {min} e {max}");
            (n != default).then(|| format!("--{key}={n}"))
        }
        Kind::Number { min, max, default } => {
            let n = value.as_f64().context("serve un numero")?;
            ensure!((min..=max).contains(&n), "deve stare fra {min} e {max}");
            ((n - default).abs() > 1e-9).then(|| format!("--{key}={n}"))
        }
        Kind::Choice { values } => {
            let text = value.as_str().context("serve una delle scelte")?;
            let at = values.iter().position(|(v, _)| *v == text).context("scelta sconosciuta")?;
            // Christmas is the one whose default in Arnis is not ours.
            (at > 0 || key == "christmas").then(|| format!("--{key}={text}"))
        }
        Kind::Shares { names } => {
            let shares = value.as_object().context("servono delle percentuali")?;
            let mut parts = Vec::new();
            for (name, share) in shares {
                ensure!(names.iter().any(|(n, _)| n == name), "nome sconosciuto: {name}");
                let n = share.as_u64().filter(|n| *n <= 200).context("ogni quantità va da 0 a 200")?;
                if n != 100 {
                    parts.push(format!("{name}={n}"));
                }
            }
            (!parts.is_empty()).then(|| format!("--{key}={}", parts.join(",")))
        }
        Kind::Seed => match value {
            Value::Null => None,
            // Text too: JavaScript cannot hold every seed as a number.
            other => {
                let text = other.as_str().map_or_else(|| other.to_string(), |s| s.trim().to_owned());
                if text.is_empty() {
                    return Ok(None);
                }
                let seed: u64 = text.parse().ok().context("il seed è un numero da 0 in su")?;
                Some(format!("--{key}={seed}"))
            }
        },
        Kind::File | Kind::Folder => {
            let text = value.as_str().context("serve un percorso")?.trim();
            if text.is_empty() {
                return Ok(None);
            }
            let path = std::path::Path::new(text);
            let found = if matches!(kind, Kind::File) { path.is_file() } else { path.is_dir() };
            ensure!(path.is_absolute() && found, "non trovo {text}");
            Some(format!("--{key}={text}"))
        }
    })
}

/// Settings that only make sense together with another one.
const NEEDS: &[(&str, &str)] = &[
    ("cave-style", "caves"),
    ("cave-ores", "caves"),
    ("cave-biomes", "caves"),
    ("cave-seed", "caves"),
    ("cave-asset-pack", "caves"),
    ("police-chase", "moving-vehicles"),
    ("loot-table", "interior"),
];

/// What Arnis refuses to build with while people play: its live land is made
/// with the usual settings. Checked against the program by `real_arnis_live`.
const NOT_LIVE: &[&str] = &[
    "river-bed",
    "surface-patches",
    "climate-mode",
    "cave-style",
    "cave-ores",
    "no-buildings",
    "loot-table",
    "building-values",
    "road-detail",
    "tree-realm",
    "tree-size-weights",
    "tree-pack-dir",
    "world-border",
    "dh-lod",
    "voxy-lod",
];

/// The command line for a Live One World.
pub fn live_arguments(settings: &Map<String, Value>, known: bool) -> Result<Vec<String>> {
    let mut settings = settings.clone();
    // Only about speed, and Arnis decides it by itself here.
    settings.remove("threads");
    let all = arguments(&settings, Some(known))?;
    let refused: Vec<&str> = SETTINGS
        .iter()
        .filter(|s| NOT_LIVE.contains(&s.key))
        .filter(|s| all.iter().any(|a| a.trim_start_matches("--").split('=').next() == Some(s.key)))
        .map(|s| s.label)
        .collect();
    ensure!(refused.is_empty(), "dal vivo si usano i valori normali di: {}", refused.join(", "));
    Ok(all)
}

/// The command line for these settings. `project` tells whether the world is a
/// One World, and whether this is an area added to an existing one.
pub fn arguments(settings: &Map<String, Value>, project: Option<bool>) -> Result<Vec<String>> {
    let mut chosen = Vec::new();
    for key in settings.keys() {
        ensure!(setting(key).is_some(), "impostazione sconosciuta: {key}");
    }
    let on = |key: &str| settings.get(key) == Some(&Value::Bool(true));
    for s in SETTINGS {
        let Some(value) = settings.get(s.key) else { continue };
        let argument = argument(s.key, s.kind, value).with_context(|| s.label)?;
        let Some(argument) = argument else { continue };
        if project.is_some() {
            ensure!(s.in_project != InProject::No, "{}: non si può usare in un progetto One World", s.label);
        }
        // What the first area decided is read from the world itself.
        if project == Some(true) && s.in_project == InProject::Fixed {
            continue;
        }
        if NEEDS.iter().any(|(key, needed)| *key == s.key && !on(needed)) {
            continue;
        }
        chosen.push(argument);
    }
    if !settings.contains_key("christmas") {
        chosen.push("--christmas=off".into());
    }
    let elsewhere = settings.get("body").and_then(Value::as_str).is_some_and(|b| b != "earth");
    ensure!(elsewhere || !on("body-gravity"), "la gravità ridotta vale solo su Luna e Marte");
    Ok(chosen)
}

pub fn profiles() -> Vec<Value> {
    PROFILES
        .iter()
        .map(|(name, about, settings)| {
            let settings: Map<String, Value> = settings
                .iter()
                .map(|(key, value)| ((*key).to_owned(), serde_json::from_str(value).unwrap_or(Value::Null)))
                .collect();
            serde_json::json!({ "name": name, "about": about, "settings": settings, "builtIn": true })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn args(settings: Value, project: Option<bool>) -> Result<Vec<String>> {
        arguments(settings.as_object().unwrap(), project)
    }

    #[test]
    fn defaults_say_nothing_and_changes_do() {
        assert_eq!(args(json!({}), None).unwrap(), ["--christmas=off"]);
        let quiet = json!({ "scale": 1, "winter": false, "no-buildings": true, "overture": true,
            "mode": "geo-terrain", "christmas": "off", "seed": "" });
        assert_eq!(args(quiet, None).unwrap(), ["--christmas=off"]);
        let loud = json!({ "scale": 0.5, "winter": true, "no-buildings": false, "overture": false,
            "ground-level": -40, "christmas": "auto", "seed": "18446744073709551615" });
        let expected = [
            "--winter=true",
            "--christmas=auto",
            "--scale=0.5",
            "--ground-level=-40",
            "--no-buildings",
            "--overture=false",
            "--seed=18446744073709551615",
        ];
        assert_eq!(args(loud, None).unwrap(), expected);
    }

    #[test]
    fn nothing_unexpected_reaches_the_command_line() {
        for bad in [
            json!({ "output-dir": "C:/" }),
            json!({ "mode": "geo-only --live" }),
            json!({ "scale": 1000 }),
            json!({ "caves": true, "cave-biomes": { "lush=1,x": 5 } }),
            json!({ "loot-table": "relativo.json" }),
            json!({ "body-gravity": true }),
        ] {
            assert!(args(bad.clone(), None).is_err(), "{bad}");
        }
    }

    #[test]
    fn projects_keep_what_the_first_area_decided() {
        let settings = json!({ "scale": 0.5, "winter": true });
        assert!(args(settings.clone(), Some(false)).unwrap().contains(&"--scale=0.5".into()));
        assert!(!args(settings, Some(true)).unwrap().contains(&"--scale=0.5".into()));
        assert!(args(json!({ "traffic-lights": true }), Some(false)).is_err());
        // Without caves their details are left out rather than refused.
        assert_eq!(args(json!({ "cave-ores": "more" }), None).unwrap(), ["--christmas=off"]);
    }

    #[test]
    fn keys_are_unique_and_profiles_valid() {
        for (i, s) in SETTINGS.iter().enumerate() {
            assert!(SETTINGS[..i].iter().all(|o| o.key != s.key), "{}", s.key);
        }
        for profile in profiles() {
            arguments(profile["settings"].as_object().unwrap(), None).unwrap();
        }
    }

    /// Every argument this list can produce, one per setting and value.
    fn all_arguments() -> Vec<String> {
        let mut all = Vec::new();
        for s in SETTINGS {
            let values = match s.kind {
                Kind::Switch { default } => vec![json!(!default)],
                Kind::Flag => vec![json!(true)],
                Kind::Without => vec![json!(false)],
                Kind::Int { min, max, .. } => vec![json!(min), json!(max)],
                Kind::Number { min, max, .. } => vec![json!(min), json!(max)],
                Kind::Choice { values } => values.iter().map(|(v, _)| json!(v)).collect(),
                Kind::Shares { names } => names.iter().map(|(n, _)| json!({ *n: 50 })).collect(),
                Kind::Seed => vec![json!("7")],
                Kind::File | Kind::Folder => continue,
            };
            all.extend(values.iter().filter_map(|v| argument(s.key, s.kind, v).unwrap()));
        }
        all
    }

    /// `ARNIS=<program> cargo test -p cairn-daemon real_arnis -- --ignored`
    #[test]
    #[ignore = "needs the Arnis program"]
    fn real_arnis_reads_every_argument() {
        let program = std::env::var("ARNIS").expect("set ARNIS to the program");
        let run = |args: &[&str]| std::process::Command::new(&program).args(args).output().unwrap();
        let known: Vec<String> = serde_json::from_slice(&run(&["--capabilities"]).stdout).unwrap();
        assert!(SETTINGS.iter().all(|s| known.iter().any(|k| k == s.key)));
        assert!(!run(&["--capabilities", "--mode=nothing"]).status.success(), "arguments are not checked");
        let all = all_arguments();
        for argument in &all {
            let output = run(&["--capabilities", argument]);
            assert!(output.status.success(), "{argument}: {}", String::from_utf8_lossy(&output.stderr));
        }
        println!("{} arguments accepted", all.len());
    }

    #[test]
    fn live_land_takes_only_what_arnis_can_build_live() {
        let live = |settings: Value| live_arguments(settings.as_object().unwrap(), false);
        assert_eq!(
            live(json!({ "threads": 4, "winter": true })).unwrap(),
            ["--winter=true", "--christmas=off"]
        );
        let refused =
            live(json!({ "road-detail": "compact", "world-border": true })).unwrap_err().to_string();
        assert!(refused.contains("dal vivo") && refused.contains(", "), "{refused}");
        assert!(NOT_LIVE.iter().all(|key| setting(key).is_some()));
    }

    /// Without the EULA the program stops before starting or downloading anything.
    #[test]
    #[ignore = "needs the Arnis program"]
    fn real_arnis_live() {
        let program = std::env::var("ARNIS").expect("set ARNIS to the program");
        let folder = std::env::temp_dir().join(format!("cairn-live-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut wrong = Vec::new();
        for argument in all_arguments() {
            let key = argument.trim_start_matches("--").split('=').next().unwrap().to_owned();
            // Photographs need a key of the user's, and are refused before this.
            if setting(&key).unwrap().in_project == InProject::No || key == "mapillary-facades" {
                continue;
            }
            let caves = super::argument("caves", setting("caves").unwrap().kind, &json!(true)).unwrap();
            let output = std::process::Command::new(&program)
                .args(caves.filter(|_| key.starts_with("cave-")))
                .args([
                    "--one-world",
                    "--live",
                    "--no-update-check",
                    "--spawn-lat=44.49",
                    "--spawn-lng=11.34",
                ])
                .args(["--world-name=x", &format!("--output-dir={}", folder.display()), &argument])
                .env("ARNIS_LIVE_SERVER_DIR", folder.join("server"))
                .stdin(std::process::Stdio::null())
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();
            assert!(!output.status.success(), "{argument}");
            let accepted = said.contains("Minecraft EULA");
            if accepted == (NOT_LIVE.contains(&key.as_str()) || key == "threads") {
                let why = said.lines().find(|l| l.contains("Error")).unwrap_or("accepted");
                wrong.push(format!("{argument}: {why}"));
            }
        }
        let _ = std::fs::remove_dir_all(&folder);
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
