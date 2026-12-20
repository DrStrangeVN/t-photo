import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { defaultDevelopParams } from "../src/types/photo";
import { api } from "../src/engine/tauriApi";

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
const report = body => fetch("/result", { method: "POST", body });
const waitFor = async (test, message) => {
  for (let attempt = 0; attempt < 200; attempt++) {
    if (test()) return;
    await sleep(20);
  }
  throw new Error(message);
};
const photos = ["a", "b"].map((id, index) => ({
  id, filename: id + ".png", path: id + ".png", width: 72 + index * 40, height: 48,
  exif: {}, format_label: "PNG", flag: "none", color_label: "none", rating: 0,
  file_size: 500, imported_at: new Date().toISOString(), develop: { ...defaultDevelopParams(), exposure: index ? 0 : -0.5 },
}));
const preview = (id) => {
  const source = document.createElement("canvas");
  source.width = photos.find(p => p.id === id).width;
  source.height = 48;
  const ctx = source.getContext("2d");
  ctx.fillStyle = id === "a" ? "red" : "blue";
  ctx.fillRect(0, 0, source.width, 48);
  return source.toDataURL();
};

async function test() {
  mockWindows("main");
  mockIPC(() => null, { shouldMockEvents: true });
  let active, pending = [], unblock;
  const slow = new Promise(resolve => { unblock = resolve; });
  const saved = new Map();
  Object.assign(api, {
    listCatalogPhotos: async () => photos,
    listCollections: async () => [], listBuiltinLuts: async () => [], listPlugins: async () => [],
    listAllPresets: async () => [], listLocalLuts: async () => [], listBrandLogos: async () => [],
    listSnapshots: async () => [], getTetherStatus: async () => ({ active: false }),
    takeOpenDocuments: async () => pending.splice(0),
    importPhotos: async paths => photos.filter(p => paths.includes(p.path)),
    setActivePhoto: async id => { active = id; },
    getPhotoThumbnailUrl: async id => preview(id),
    getPhotoPreviewUrl: async id => { if (id === "a") await slow; return preview(id); },
    savePhotoDevelop: async (id, params) => saved.set(id, params.exposure),
  });
  await import("../src/main");
  const slider = () => document.querySelector('input[aria-label^="Exposure ("]');
  const edit = value => {
    const input = slider();
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  };
  await waitFor(() => active === "a" && slider()?.value === "-0.5", "Studio boot failed");
  edit("0.5");
  await waitFor(() => slider()?.value === "0.5", "First edit failed");
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight" }));
  await waitFor(() => active === "b" && slider()?.value === "0", "Photo selection failed");
  edit("1");
  const canvas = () => document.querySelector("canvas[width='112'][height='48']");
  await waitFor(canvas, "Second preview missing");
  unblock();
  await sleep(400);
  if (!canvas()) throw new Error("Late preview replaced current photo");
  if (saved.get("a") !== 0.5 || saved.get("b") !== 1) throw new Error("Debounced edit lost " + JSON.stringify([...saved]) + " slider=" + slider()?.value);
  const gl = canvas().getContext("webgl2");
  const ext = gl.getExtension("WEBGL_lose_context");
  const before = canvas().toDataURL();
  ext.loseContext();
  await waitFor(() => document.body.innerText.includes("khôi phục GPU"), "Loss not observed");
  ext.restoreContext();
  await waitFor(() => !gl.isContextLost() && canvas()?.toDataURL() === before, "Recovery mismatch");
  pending.push("a.png");
  await emit("open-documents");
  await waitFor(() => active === "a" && document.querySelector("canvas[width='72'][height='48']"), "Open event failed");
}
window.addEventListener("error", e => report(e.message));
test().then(() => report("ok"), err => report(String(err)));
