// Every command the interface sends must be in the Tauri allow list, or be an
// operation of the CairnAdmin plugin.
import { readFileSync, readdirSync } from "node:fs";

const main = readFileSync("src-tauri/src/main.rs", "utf8");
const allowed = new Set(main.match(/const METHODS[^;]*;/s)[0].match(/[a-z]+\.[A-Za-z]+/g));
const events = new Set(["instance.state"]);
const plugin = readFileSync("../../plugin/src/main/java/dev/cairn/admin/ServerOperations.java", "utf8");
const operations = new Set([...plugin.matchAll(/all\.add(?:Slow)?\("([a-z]+\.[A-Za-z]+)"/g)].map(([, name]) => name));
const spaces = new Set([...allowed, ...operations].map((method) => method.split(".")[0]));

const missing = readdirSync("src")
  .flatMap((file) => [...readFileSync(`src/${file}`, "utf8").matchAll(/["']([a-z]+)\.([A-Za-z]+)["']/g)])
  .filter(([, space]) => spaces.has(space))
  .map(([, space, name]) => `${space}.${name}`)
  .filter((method) => !allowed.has(method) && !operations.has(method) && !events.has(method));

if (missing.length) {
  console.error(`Blocked by src-tauri/src/main.rs: ${[...new Set(missing)].join(", ")}`);
  process.exit(1);
}
