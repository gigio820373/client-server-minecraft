// Photographs the real Windows app through WebView2's debugging port.
const { chromium } = require("playwright-core");

(async () => {
  const browser = await chromium.connectOverCDP("http://127.0.0.1:9222");
  const page = browser.contexts()[0].pages()[0];
  const shot = async (name) => {
    await page.waitForTimeout(4000);
    await page.screenshot({ path: `shots/windows-${name}.png` });
    console.log("ok", name);
  };
  const click = (text) => page.getByRole("button", { name: text }).first().click();

  await click("Nuovo server");
  await shot("nuovo-server");
  await click(/demo/);
  await shot("console");
  for (const [button, name] of [["Amici", "amici"], ["Prestazioni", "auto-tuner"], ["Backup", "backup"]]) {
    await page.getByRole("tab", { name: button }).click();
    await shot(name);
  }
  await click("Telegram e Discord");
  await shot("telegram-discord");
  await browser.close();
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
