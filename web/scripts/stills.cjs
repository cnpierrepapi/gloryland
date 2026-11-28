// Stills of the world (dev helper). Usage: node scripts/stills.cjs [baseUrl] [prefix]
const { chromium } = require("playwright");
const base = process.argv[2] || "http://127.0.0.1:4321";
const prefix = process.argv[3] || "world";
(async () => {
  const b = await chromium.launch({ args: ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });
  const p = await b.newPage({ viewport: { width: 1440, height: 810 } });
  const errs = [];
  p.on("pageerror", (e) => errs.push(e.message));
  p.on("console", (m) => m.type() === "error" && errs.push(m.text()));
  await p.goto(`${base}/?stills`, { waitUntil: "networkidle" });
  await p.waitForFunction(() => window.__world, null, { timeout: 30000 });
  await p.waitForTimeout(2500);
  await p.screenshot({ path: `stills/${prefix}-1-home.png` });
  const shots = [["2-kenya", -1.6, 36.4, 22], ["3-himalaya", 30, 86, 40], ["4-mediterranean", 36, 20, 60], ["5-java", -7.3, 111, 30]];
  // Close on two peoples: Olorgesailie (1) and Steinheim (5), as a click on their plates does.
  for (const [name, id] of [["6-people-olorgesailie", 1], ["7-people-steinheim", 5], ["8-people-naledi", 4]]) {
    await p.evaluate((i) => window.__world.people.select(i), id);
    await p.waitForFunction(() => window.__world.controls.distance < 6, null, { timeout: 20000 });
    await p.waitForTimeout(1500);
    await p.screenshot({ path: `stills/${prefix}-${name}.png` });
  }
  for (const [name, lat, lon, d] of shots) {
    await p.evaluate(([a, b2, c]) => window.__world.flyTo(a, b2, c), [lat, lon, d]);
    await p.waitForTimeout(2300);
    await p.screenshot({ path: `stills/${prefix}-${name}.png` });
  }
  console.log("errors:", errs.length ? errs.slice(0, 4) : "none");
  await b.close();
})();
