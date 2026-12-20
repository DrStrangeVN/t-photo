import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, readFile, rm, stat } from "node:fs/promises";
import { createServer } from "node:net";
import { homedir, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const installed = process.argv.includes("--installed");
const version = JSON.parse(await readFile(join(root, "package.json"), "utf8")).version;
const app = installed ? "/Applications/T-Photo.app" :
  resolve(root, process.env.CARGO_TARGET_DIR || "target", "aarch64-apple-darwin/release/bundle/macos/T-Photo.app");
const binary = join(app, "Contents/MacOS/t-photo-mcp");
const rpc = (method, id) => ({ jsonrpc: "2.0", method, id, params: {} });
const requests = ["initialize", "tools/list", "resources/list"].map(rpc);
function verify([init, tools, resources]) {
  assert.equal(init.result.serverInfo.version, version);
  assert.equal(init.result.protocolVersion, "2025-03-26");
  const list = tools.result.tools;
  assert.equal(new Set(list.map(t => t.name)).size, 40);
  assert.equal(list.length, 40);
  const actions = list.find(t => t.name === "studio_live_command").inputSchema.properties.action.enum;
  assert.equal(new Set(actions).size, 22);
  assert.deepEqual(resources.result.resources.map(r => r.uri).sort(), [
    "tphoto://logos/catalog", "tphoto://plugins/catalog", "tphoto://presets/catalog", "tphoto://studio/state",
  ]);
}
async function post(url, data, token, origin) {
  const headers = { "Content-Type": "application/json" };
  if (token) headers.Authorization = "Bearer " + token;
  if (origin) headers.Origin = origin;
  return fetch(url, { method: "POST", headers, body: JSON.stringify(data), signal: AbortSignal.timeout(5000) });
}
async function readSecret(path) {
  assert.equal((await stat(path)).mode & 0o777, 0o600);
  return (await readFile(path, "utf8")).trim();
}
async function freePort() {
  const socket = createServer();
  socket.listen(0, "127.0.0.1");
  await once(socket, "listening");
  const { port } = socket.address();
  socket.close();
  await once(socket, "close");
  return port;
}
const dataDir = await mkdtemp(join(tmpdir(), "tphoto-smoke-"));
const env = { ...process.env, TPHOTO_DATA_DIR: dataDir };
for (const key of ["TPHOTO_MCP_REMOTE_TOKEN", "TPHOTO_BRIDGE_TOKEN", "TPHOTO_MCP_PORT"]) delete env[key];
let child;
try {
  for (const path of installed ? [binary, join(homedir(), ".cargo/bin/t-photo-mcp")] : [binary]) {
    const input = requests.map(r => JSON.stringify(r)).join("\n") + "\n";
    const proc = spawnSync(path, [], { encoding: "utf8", input, env, timeout: 15000, maxBuffer: 8 * 1024 * 1024 });
    assert.equal(proc.status, 0, proc.error?.message || "stdio exited abnormally");
    verify(proc.stdout.trim().split("\n").map(line => JSON.parse(line)));
    console.log("PASS stdio", version, "40 tools, 4 resources, 22 actions");
  }
  const oversized = " ".repeat(4 * 1024 * 1024 + 1) + "\n";
  const bounded = spawnSync(binary, [], {
    input: oversized + JSON.stringify(rpc("ping", 9)) + "\n", encoding: "utf8", timeout: 15000, env,
  });
  assert.equal(bounded.status, 0);
  const [rejected, ping] = bounded.stdout.trim().split("\n").map(line => JSON.parse(line));
  assert.equal(rejected.error.code, -32600);
  assert.equal(ping.id, 9);
  assert.deepEqual(ping.result, {});

  const cases = [
    ["jpeg", "jpg", "jpeg", 8], ["png", "png", "png", 8], ["png16", "png", "png", 16],
    ["tiff", "tif", "tiff", 8], ["tiff16", "tif", "tiff", 16], ["webp", "webp", "webp", 8],
    ["avif", "avif", "avif", 8], ["heic", "heic", "heic", 8],
  ];
  const os = spawnSync("sw_vers", ["-productVersion"], { encoding: "utf8" });
  if (parseInt(os.stdout, 10) >= 15) cases.push(["hdrjpeg", "jpg", "jpeg", 8]);
  const inputPath = join(root, "src-tauri/icons/128x128.png");
  const jobs = cases.map(([format, ext], id) => ({
    ...rpc("tools/call", id),
    params: { name: "develop_image", arguments: {
      input_path: inputPath, params: {}, format, output_path: join(dataDir, format + "." + ext),
    } },
  }));
  const exported = spawnSync(binary, [], {
    input: jobs.map(job => JSON.stringify(job)).join("\n") + "\n", encoding: "utf8", timeout: 60000, env,
  });
  assert.equal(exported.status, 0);
  const replies = exported.stdout.trim().split("\n").map(line => JSON.parse(line));
  assert.equal(replies.length, jobs.length);
  for (const { id, result } of replies) {
    const [format, , container, depth] = cases[id];
    assert.equal(result.isError, false, "Export failed for " + format);
    const file = jobs[id].params.arguments.output_path;
    const probe = spawnSync("/usr/bin/sips", ["-g", "bitsPerSample", "-g", "format", file], { encoding: "utf8" });
    assert.equal(probe.status, 0);
    assert.ok(probe.stdout.includes("format: " + container), "Wrong container for " + format);
    assert.ok(probe.stdout.includes("bitsPerSample: " + depth), "Wrong bit depth for " + format);
    if (format === "hdrjpeg") assert.ok((await readFile(file)).includes("urn:iso:std:iso:ts:21496:-1"));
  }
  console.log("PASS oversized stdio recovery and", cases.length, "image encoders");
  const port = await freePort();
  child = spawn(binary, ["--serve-muse", "--enable-full", "--port", String(port)], { env, stdio: "ignore" });
  await once(child, "spawn");
  const url = `http://127.0.0.1:${port}/muse/mcp`;
  let ready = false;
  for (let n = 0; n < 100 && child.exitCode === null; n++) {
    const res = await post(url, requests[0]).catch(() => null);
    if (res?.status === 401) { ready = true; break; }
    await sleep(100);
  }
  assert.ok(ready, "Muse did not start with required authentication");
  const token = await readSecret(join(dataDir, "security/.mcp-remote-token"));
  assert.equal((await post(url, requests[0], token, "https://localhost.invalid")).status, 403);
  verify(await Promise.all(requests.map(async req => {
    const response = await post(url, req, token);
    assert.equal(response.status, 200);
    return response.json();
  })));
  console.log("PASS isolated Muse full, 0600, Bearer, Origin and parallel RPC");
  if (installed) {
    const live = join(homedir(), "Library/Application Support/T-Photo");
    const bridge = "http://127.0.0.1:37421";
    const health = await (await fetch(bridge + "/health", { signal: AbortSignal.timeout(5000) })).json();
    assert.equal(health.version, version);
    assert.equal(health.status, "online");
    const command = bridge + "/api/mcp/command";
    assert.equal((await post(command, { action: "get_state" })).status, 401);
    const key = await readSecret(join(live, "bridge.token"));
    assert.equal((await post(command, { action: "get_state" }, key, "http://localhost.invalid")).status, 403);
    assert.equal((await post(command, { action: "get_state" }, key)).status, 200);
    const endpoint = "http://127.0.0.1:54834/muse/mcp";
    assert.equal((await post(endpoint, requests[0])).status, 401);
    const auth = await readSecret(join(live, "security/.mcp-remote-token"));
    const reply = await post(endpoint, requests[0], auth);
    const message = await reply.json();
    if (reply.status === 403) {
      assert.equal(message.error.code, -32001);
      console.log("PASS installed Bridge and Muse (disabled in settings, -32001)");
    } else {
      assert.equal(reply.status, 200);
      assert.equal(message.result.serverInfo.version, version);
      console.log("PASS installed Bridge and Muse (enabled)");
    }
  }
} finally {
  if (child?.pid && child.exitCode === null && child.signalCode === null) {
    const closed = once(child, "exit");
    child.kill("SIGTERM");
    const timeout = setTimeout(() => child.kill("SIGKILL"), 3000);
    try { await closed; } finally { clearTimeout(timeout); }
  }
  await rm(dataDir, { recursive: true, force: true });
}
