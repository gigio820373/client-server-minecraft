// Test players for a local offline server. Arguments: port, count, version.
const mineflayer = require("mineflayer");

const [port, count, version] = [Number(process.argv[2]), Number(process.argv[3]), process.argv[4]];
let left = count;

// The daemon holds our input open: when it goes away, so do we.
process.stdin.on("end", () => process.exit(0));
process.stdin.on("error", () => process.exit(0));
process.stdin.resume();

function gone() {
  if (--left <= 0) process.exit(0);
}

function join(n) {
  const name = `CairnBot${n}`;
  const bot = mineflayer.createBot({ host: "127.0.0.1", port, username: name, auth: "offline", version });
  let walking;
  bot.once("spawn", () => {
    console.log(`${name} è entrato`);
    walking = setInterval(() => {
      bot.look(Math.random() * Math.PI * 2, 0, false);
      bot.setControlState("forward", Math.random() < 0.7);
      bot.setControlState("jump", Math.random() < 0.3);
    }, 2000);
  });
  bot.on("death", () => console.log(`${name} è morto e rinasce`));
  bot.on("kicked", (reason) => console.log(`${name} espulso: ${JSON.stringify(reason)}`));
  bot.on("error", (e) => console.log(`${name}: ${e.message}`));
  bot.once("end", () => {
    clearInterval(walking);
    console.log(`${name} è uscito`);
    gone();
  });
}

for (let i = 0; i < count; i++) {
  setTimeout(() => {
    try {
      join(i + 1);
    } catch (e) {
      console.log(e.message);
      gone();
    }
  }, i * 1500);
}
