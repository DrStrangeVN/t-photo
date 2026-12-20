// Real React + Metal rendering, with deterministic timing at the Tauri IPC boundary.
import { build } from "vite";
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const result = await build({
  root, configFile: false, logLevel: "error", esbuild: { jsx: "automatic" },
  build: {
    write: false, target: "es2022",
    rollupOptions: { input: join(root, "scripts/studio-fixture.js"), output: { inlineDynamicImports: true } },
  },
});
const bundle = result.output.find(item => item.type === "chunk").code;
const server = createServer((req, res) => {
  if (req.url === "/bundle.js") {
    res.writeHead(200, { "Content-Type": "text/javascript" });
    return res.end(bundle);
  }
  if (req.url === "/result" && req.method === "POST") {
    let status = "";
    req.setEncoding("utf8");
    req.on("data", chunk => { status += chunk; });
    req.on("end", () => { res.end(); server.emit("report", status); });
    return;
  }
  res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
  res.end('<div id="root"></div><script type="module" src="/bundle.js"></script>');
});
server.listen(0, "127.0.0.1");
await once(server, "listening");
const profile = await mkdtemp(join(tmpdir(), "tphoto-studio-"));
const browser = spawn("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", [
  "--headless=new", "--no-first-run", "--no-default-browser-check",
  "--use-gl=angle", "--use-angle=metal", "--enable-webgl", "--window-size=1440,900",
  "--user-data-dir=" + profile, "http://127.0.0.1:" + server.address().port,
], { stdio: "ignore" });
try {
  await once(browser, "spawn");
  const [status] = await once(server, "report", { signal: AbortSignal.timeout(25000) });
  if (status !== "ok") throw new Error(status);
  console.log("PASS React preview race, independent slider saves, Finder queue and context recovery");
} finally {
  server.close();
  if (browser.pid && browser.exitCode === null && browser.signalCode === null) {
    const exit = once(browser, "exit");
    browser.kill();
    await exit;
  }
  await rm(profile, { recursive: true, force: true, maxRetries: 3 });
}
