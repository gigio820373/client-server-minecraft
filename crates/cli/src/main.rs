//! `cairn`: a thin IPC client, used for development and end-to-end tests.

use anyhow::{bail, Context, Result};
use cairn_client::Client;
use cairn_protocol::rpc::*;
use serde_json::{json, Value};
use std::time::Duration;

const USAGE: &str = "usage: cairn <command>
  daemon start | stop [--detach] | info
  create <name> [--keep-running] [--stop-timeout <secs>] -- <program> [args...]
  list
  start|stop|kill|delete <name>
  send <name> <line...>
  versions <type>
  server create <name> --type <vanilla|paper|fabric|quilt|forge|neoforge> --version <v> --accept-eula
         [--loader-version <v>]
         [--memory <MB>] [--port <n>] [--lan] [--keep-running] [--experimental] [--allow-x64]
  java list | java import <path-to-java>
  logs <name> [--follow]
  modpack import <name> <file|folder> [--accept-eula] [--keep <jar>] [--exclude <jar>] [--modrinth]
         [--minecraft <v>] [--loader <id>] [--memory <MB>] [--port <n>] [--lan]
         (without --accept-eula it only shows the review)
  modpack curseforge-key <key>
  mods <name> [enable|disable <jar>]
  backup <name> [create [note] | restore <id> | delete <id> | auto <hours> <keep>]
         (auto 0 switches scheduled backups off)
  diagnose <name> | metrics <name> | memory <name> <MB> | port <name> <n>";

const CLIENT: &str = concat!("cli/", env!("CARGO_PKG_VERSION"));

async fn connect() -> Result<Client> {
    Client::connect(CLIENT).await
}

async fn id_of(client: &mut Client, name: &str) -> Result<String> {
    let list: Vec<InstanceView> = serde_json::from_value(client.call("instance.list", Value::Null).await?)?;
    list.into_iter()
        .find(|i| i.spec.name.eq_ignore_ascii_case(name) || i.spec.id == name)
        .map(|i| i.spec.id)
        .with_context(|| format!("no instance named '{name}'"))
}

fn server_params(name: &str, options: &[&str]) -> Result<Value> {
    let mut params = json!({ "name": name });
    let mut options = options.iter();
    while let Some(&option) = options.next() {
        let mut value = || options.next().copied().context(USAGE);
        match option {
            "--type" => params["provider"] = json!(value()?),
            "--version" => params["version"] = json!(value()?),
            "--loader-version" => params["loaderVersion"] = json!(value()?),
            "--memory" => params["memoryMb"] = json!(value()?.parse::<u32>()?),
            "--port" => params["port"] = json!(value()?.parse::<u16>()?),
            "--lan" => params["lan"] = json!(true),
            "--accept-eula" => params["acceptEula"] = json!(true),
            "--experimental" => params["experimental"] = json!(true),
            "--allow-x64" => params["allowEmulation"] = json!(true),
            "--keep-running" => params["lifecycle"] = json!("keep_running"),
            _ => bail!("{USAGE}"),
        }
    }
    Ok(params)
}

async fn import_pack(name: &str, path: &str, options: &[&str]) -> Result<()> {
    let mut inspect = json!({ "path": std::path::absolute(path)? });
    let mut create = json!({ "name": name });
    let mut decisions = serde_json::Map::new();
    let mut options = options.iter();
    while let Some(&option) = options.next() {
        let mut value = || options.next().copied().context(USAGE);
        match option {
            "--modrinth" => inspect["askModrinth"] = json!(true),
            "--minecraft" => inspect["minecraft"] = json!(value()?),
            "--loader" => inspect["loader"] = json!(value()?),
            "--keep" | "--exclude" => {
                decisions.insert(value()?.to_owned(), json!(option.trim_start_matches('-')));
            }
            "--memory" => create["memoryMb"] = json!(value()?.parse::<u32>()?),
            "--port" => create["port"] = json!(value()?.parse::<u16>()?),
            "--lan" => create["lan"] = json!(true),
            "--accept-eula" => create["acceptEula"] = json!(true),
            _ => bail!("{USAGE}"),
        }
    }
    let mut client = connect().await?;
    let job = client.call("modpack.inspect", inspect).await?;
    let review = follow_job(&mut client, job["jobId"].as_u64().context("no job id")?).await?;
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    println!(
        "{} · Minecraft {} · {}",
        text(&review["name"]),
        text(&review["minecraft"]),
        text(&review["loader"])
    );
    for m in review["mods"].as_array().into_iter().flatten() {
        let (excluded, ask) = (m["quarantined"] == true, m["ask"] == true);
        if excluded || ask {
            let state = if excluded { "esclusa" } else { "tenuta" };
            let doubt = if ask { " (da decidere)" } else { "" };
            println!("  {state}{doubt}\t{}\t{}", text(&m["file"]), text(&m["reason"]));
        }
    }
    for missing in review["missing"].as_array().into_iter().flatten() {
        println!("  manca '{}', richiesta da '{}'", text(&missing["id"]), text(&missing["requiredBy"]));
    }
    for warning in review["warnings"].as_array().into_iter().flatten() {
        println!("  attenzione: {}", text(warning));
    }
    if create["acceptEula"] != true {
        return Ok(());
    }
    create["draftId"] = review["draftId"].clone();
    create["decisions"] = Value::Object(decisions);
    let job = client.call("modpack.create", create).await?;
    let server = follow_job(&mut client, job["jobId"].as_u64().context("no job id")?).await?;
    println!("{}", text(&server["id"]));
    Ok(())
}

async fn follow_job(client: &mut Client, job_id: u64) -> Result<Value> {
    let mut shown = String::new();
    loop {
        let job: Job = serde_json::from_value(client.call("job.get", json!({ "jobId": job_id })).await?)?;
        let line = match job.total {
            Some(total) if total > 0 => format!("{} {}%", job.stage, job.done * 100 / total / 10 * 10),
            _ => job.stage.clone(),
        };
        match job.state {
            JobState::Running => {
                if line != shown {
                    eprintln!("{line}");
                    shown = line;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            JobState::Done => return Ok(job.result.unwrap_or_default()),
            JobState::Failed => bail!("{}", job.error.unwrap_or_default()),
            JobState::Cancelled => bail!("cancelled"),
        }
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();

    match args.as_slice() {
        ["daemon", "start"] => {
            let started = cairn_client::ensure_daemon(CLIENT).await?;
            println!("cairnd {}", if started { "started" } else { "is already running" });
        }
        ["daemon", "stop", rest @ ..] => {
            let detach = rest == ["--detach"];
            connect().await?.call("system.shutdown", json!({ "detach": detach })).await?;
        }
        ["daemon", "info"] => {
            let info = connect().await?.call("system.info", Value::Null).await?;
            println!("{}", serde_json::to_string_pretty(&info)?);
        }
        ["create", name, rest @ ..] => {
            let split = rest.iter().position(|a| *a == "--").context(USAGE)?;
            let mut params = json!({ "name": name });
            let mut options = rest[..split].iter();
            while let Some(option) = options.next() {
                match *option {
                    "--keep-running" => params["lifecycle"] = json!("keep_running"),
                    "--stop-timeout" => {
                        params["stopTimeoutSecs"] = json!(options.next().context(USAGE)?.parse::<u64>()?)
                    }
                    _ => bail!("{USAGE}"),
                }
            }
            let (program, program_args) = rest[split + 1..].split_first().context(USAGE)?;
            params["program"] = json!(program);
            params["args"] = json!(program_args);
            let created = connect().await?.call("instance.create", params).await?;
            println!("{}", created["id"].as_str().unwrap_or_default());
        }
        ["versions", provider] => {
            let params = json!({ "provider": provider });
            let versions = connect().await?.call("catalog.versions", params).await?;
            for version in serde_json::from_value::<Vec<String>>(versions)? {
                println!("{version}");
            }
        }
        ["server", "create", name, options @ ..] => {
            let params = server_params(name, options)?;
            let mut client = connect().await?;
            let job = client.call("server.create", params).await?;
            let server = follow_job(&mut client, job["jobId"].as_u64().context("no job id")?).await?;
            println!("{}", server["id"].as_str().unwrap_or_default());
        }
        ["modpack", "import", name, path, options @ ..] => import_pack(name, path, options).await?,
        ["modpack", "curseforge-key", key] => {
            connect().await?.call("modpack.setCurseforgeKey", json!({ "key": key })).await?;
        }
        ["mods", name, rest @ ..] => {
            let mut client = connect().await?;
            let id = id_of(&mut client, name).await?;
            let list = match rest {
                [] => client.call("instance.mods", json!({ "instanceId": id })).await?,
                [action @ ("enable" | "disable"), file] => {
                    let params = json!({ "instanceId": id, "file": file, "enabled": *action == "enable" });
                    client.call("instance.setMod", params).await?
                }
                _ => bail!("{USAGE}"),
            };
            for m in list.as_array().into_iter().flatten() {
                let state = if m["quarantined"] == true { "quarantena" } else { "attiva" };
                println!(
                    "{state}\t{}\t{}",
                    m["file"].as_str().unwrap_or_default(),
                    m["reason"].as_str().unwrap_or_default()
                );
            }
        }
        ["backup", name, rest @ ..] => {
            let mut client = connect().await?;
            let id = id_of(&mut client, name).await?;
            match rest {
                [] => {
                    let list = client.call("backup.list", json!({ "instanceId": id })).await?;
                    for b in list["backups"].as_array().into_iter().flatten() {
                        println!(
                            "{}\t{}\t{} file\t{} byte\t{}",
                            b["id"].as_str().unwrap_or_default(),
                            b["kind"].as_str().unwrap_or_default(),
                            b["files"],
                            b["bytes"],
                            b["note"].as_str().unwrap_or_default()
                        );
                    }
                }
                ["create", words @ ..] => {
                    let params = json!({ "instanceId": id, "note": words.join(" ") });
                    let job = client.call("backup.create", params).await?;
                    let info = follow_job(&mut client, job["jobId"].as_u64().context("no job id")?).await?;
                    println!("{}", info["id"].as_str().unwrap_or_default());
                }
                ["restore", backup] => {
                    let params = json!({ "instanceId": id, "backupId": backup });
                    let job = client.call("backup.restore", params).await?;
                    follow_job(&mut client, job["jobId"].as_u64().context("no job id")?).await?;
                }
                ["delete", backup] => {
                    client.call("backup.delete", json!({ "instanceId": id, "backupId": backup })).await?;
                }
                ["auto", hours, keep] => {
                    let params = json!({ "instanceId": id, "everyHours": hours.parse::<u32>()?, "keep": keep.parse::<u32>()? });
                    client.call("backup.setPolicy", params).await?;
                }
                _ => bail!("{USAGE}"),
            }
        }
        [what @ ("diagnose" | "metrics"), name] => {
            let mut client = connect().await?;
            let id = id_of(&mut client, name).await?;
            let result = client.call(&format!("instance.{what}"), json!({ "instanceId": id })).await?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        ["memory", name, mb] => {
            let mut client = connect().await?;
            let id = id_of(&mut client, name).await?;
            let params = json!({ "instanceId": id, "memoryMb": mb.parse::<u32>()? });
            client.call("instance.setMemory", params).await?;
        }
        ["port", name, port] => {
            let mut client = connect().await?;
            let id = id_of(&mut client, name).await?;
            let params = json!({ "instanceId": id, "port": port.parse::<u16>()? });
            client.call("instance.setPort", params).await?;
        }
        ["java", "list"] => {
            let list = connect().await?.call("java.list", Value::Null).await?;
            println!("{}", serde_json::to_string_pretty(&list)?);
        }
        ["java", "import", path] => {
            let path = std::path::absolute(path)?;
            let params = json!({ "path": path });
            let result = connect().await?.call("java.import", params).await?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        ["list"] => {
            let list = connect().await?.call("instance.list", Value::Null).await?;
            for i in serde_json::from_value::<Vec<InstanceView>>(list)? {
                let pid = i.pid.map_or_else(|| "-".into(), |p| p.to_string());
                println!("{}\t{:?}\t{pid}\t{}", i.spec.name, i.state, i.spec.id);
            }
        }
        [action @ ("start" | "stop" | "kill" | "delete"), name] => {
            let mut client = connect().await?;
            let id = id_of(&mut client, name).await?;
            client.call(&format!("instance.{action}"), json!({ "instanceId": id })).await?;
        }
        ["send", name, words @ ..] if !words.is_empty() => {
            let mut client = connect().await?;
            let id = id_of(&mut client, name).await?;
            let params = json!({ "instanceId": id, "line": words.join(" ") });
            client.call("instance.command", params).await?;
        }
        ["logs", name, rest @ ..] => {
            let follow = rest == ["--follow"];
            let mut client = connect().await?;
            let id = id_of(&mut client, name).await?;
            let mut offset = 0;
            loop {
                let params = json!({ "instanceId": id, "fromOffset": offset });
                let logs: LogsResult = serde_json::from_value(client.call("instance.logs", params).await?)?;
                for line in &logs.lines {
                    println!("{line}");
                }
                offset = logs.next_offset;
                if logs.lines.is_empty() {
                    if !follow {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
            }
        }
        _ => bail!("{USAGE}"),
    }
    Ok(())
}
