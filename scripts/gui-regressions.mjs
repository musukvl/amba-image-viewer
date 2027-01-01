// Run against a production build on a private display (xvfb-run -a npm run test:gui).
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import { fileURLToPath, pathToFileURL } from "node:url";
import path from "node:path";
import { _electron } from "playwright-core";
import electron from "electron";

const root = fs.mkdtempSync(path.join(os.tmpdir(), "amba-gui-"));
function folder(...names) {
  const dir = fs.mkdtempSync(path.join(root, "photos-"));
  for (const name of names) {
    const ext = name.toLowerCase().endsWith(".xmp") ? "xmp" : "jpg";
    fs.copyFileSync(new URL(`./fixtures/alpha.${ext}`, import.meta.url), path.join(dir, name));
  }
  return dir;
}
const env = { ...process.env, HOME: root, AMBA_CONFIG_DIR: path.join(root, "settings"), XDG_CONFIG_HOME: root + "/config",
  XDG_CACHE_HOME: root + "/cache", XDG_DATA_HOME: root + "/data" };
delete env.VITE_DEV_SERVER_URL;
delete env.WAYLAND_DISPLAY;
const packaged = process.env.AMBA_GUI_EXECUTABLE;
const flags = process.platform === "linux" ? ["--ozone-platform=x11"] : [];
if (!packaged || process.env.AMBA_TEST_NO_SANDBOX === "1") flags.push("--no-sandbox");
const launchImage = path.join(folder(), "launch.PnG");
fs.copyFileSync(new URL("./fixtures/formats/square.png", import.meta.url), launchImage);
const app = await _electron.launch({
  executablePath: packaged || electron,
  chromiumSandbox: Boolean(packaged) && process.env.AMBA_TEST_NO_SANDBOX !== "1",
  args: [...(packaged ? [] : ["."]), ...flags, "--user-data-dir=" + path.join(root, "profile"), "--", launchImage], env,
});
function readNativeClipboard(format) {
  return app.evaluate(async ({ clipboard }, name) => {
    const type = `electron application/osclipboard;format="${name}"`;
    const item = (await clipboard.read()).find(entry => entry.types.includes(type));
    return item ? Array.from(await (await item.getType(type)).bytes()) : [];
  }, format);
}
let page;
try {
  let offline = false;
  await app.context().route("https://tile.openstreetmap.org/**", route => offline
    ? route.abort("internetdisconnected")
    : route.fulfill({ path: fileURLToPath(new URL("./fixtures/alpha.jpg", import.meta.url)), contentType: "image/jpeg" }));
  page = await app.firstWindow();
  await page.locator(".viewer-zoom").waitFor({ timeout: 10000 });
  assert.equal(await page.locator(".viewer-filename").textContent(), "launch.PnG");
  console.log("PASS #150 launching with an image path opens the viewer");
  // Model Dock reactivation on a Linux test display. Let the real window
  // shutdown handler stop the backend, but keep this test process alive.
  if (process.platform === "linux") {
    await page.waitForFunction(() => document.querySelector(".address-input")?.value);
    const reopened = app.waitForEvent("window", { timeout: 10000 });
    await app.evaluate(({ app, BrowserWindow }) => {
      app.once("before-quit", event => {
        event.preventDefault();
        setImmediate(() => app.emit("activate"));
      });
      BrowserWindow.getAllWindows()[0].close();
    });
    page = await reopened;
    await page.waitForFunction(() => document.querySelector(".address-input")?.value);
    console.log("PASS #138 #143 viewer reactivation after the last window closes (simulated on Linux)");
  }
  page.setDefaultTimeout(10000);
  const address = page.locator(".address-input");
  const cards = page.locator(".thumb-card");
  const options = page.getByRole("button", { name: "File tree options" });
  const hidden = page.getByRole("menuitemcheckbox", { name: "Show hidden" });
  const key = shortcut => page.keyboard.press(shortcut);
  async function navigate(dir, waitForInfo = true) {
    await address.fill(dir);
    await address.press("Enter");
    await page.waitForFunction(({ dir, waitForInfo }) => {
      const input = document.querySelector(".address-input");
      return input.value === dir && document.activeElement !== input &&
        (!waitForInfo || document.querySelector(".info-pane")?.innerText.includes(dir));
    }, { dir, waitForInfo });
  }
  await page.waitForFunction(() => document.querySelector(".address-input")?.value);
  async function zoomGrid(delta) {
    const height = await page.locator(".thumb-frame").first().evaluate(frame => frame.clientHeight);
    await page.keyboard.down("Control");
    await page.mouse.wheel(0, delta);
    await page.keyboard.up("Control");
    await page.waitForFunction(height => document.querySelector(".thumb-frame").clientHeight !== height, height);
  }
  {
    const dir = folder(...Array.from({ length: 60 }, (_, i) => String(i).padStart(2, "0") + ".jpg"));
    await navigate(dir);
    const grid = page.locator(".folder-grid");
    const frame = cards.first().locator(".thumb-frame");
    await page.waitForFunction(() => document.querySelector(".thumb-card img")?.naturalWidth);
    const initial = await frame.boundingBox();
    assert.equal(initial.width, 240);
    assert.equal(initial.height, 160);
    assert.equal(await frame.evaluate(el => getComputedStyle(el).backgroundColor), "rgba(0, 0, 0, 0)");
    assert.equal(await frame.locator("img").evaluate(img => getComputedStyle(img).objectFit), "contain");
    if (process.platform === "linux") {
      assert.equal(await frame.locator("img").evaluate(img => img.naturalWidth), 256);
    }
    assert(await cards.count() < 60);
    await cards.first().click();
    await grid.hover({ position: { x: 90, y: 120 } });
    await page.mouse.wheel(0, 900);
    await page.waitForFunction(() => document.querySelector(".folder-grid").scrollTop > 600);
    const underPointer = () => grid.evaluate(element => {
      const rect = element.getBoundingClientRect();
      return document.elementFromPoint(rect.x + 90, rect.y + 120)?.closest(".thumb-card")?.textContent;
    });
    const target = await underPointer();
    assert(target?.endsWith(".jpg"));
    await zoomGrid(-100);
    const enlarged = await frame.boundingBox();
    assert(enlarged.height > initial.height);
    assert.equal(enlarged.height, Math.round(enlarged.width * 2 / 3));
    assert.equal(await underPointer(), target);
    if (process.platform === "linux") {
      await page.waitForFunction(target => [...document.querySelectorAll(".thumb-card img")]
        .some(img => img.alt === target && img.naturalWidth === 512), target);
    }
    await zoomGrid(100);
    assert.equal((await frame.boundingBox()).height, initial.height);
    for (let step = 0; step < 4; step++) await zoomGrid(-100);
    assert.equal(await underPointer(), target);
    if (process.platform === "linux") {
      await page.waitForFunction(target => [...document.querySelectorAll(".thumb-card img")]
        .some(img => img.alt === target && decodeURIComponent(img.src).includes("/xx-large/")), target);
    }
  }
  const mixed = folder("00.jpg", "08.jfif", "09.jpe");
  const samples = ["aPNG", "Avif", "BMP", "cur", "gif", "ico", "PnG", "svg", "WebP"];
  for (const ext of samples) {
    fs.copyFileSync(new URL(`./fixtures/formats/square.${ext.toLowerCase()}`, import.meta.url),
      path.join(mixed, "square." + ext));
  }
  fs.writeFileSync(path.join(mixed, "broken.png"), "invalid");
  await navigate(mixed);
  await page.waitForFunction(() => document.querySelector(".thumb-frame")?.clientHeight === 160);
  assert.equal(await page.locator(".folder-grid").evaluate(grid => grid.scrollTop), 0);
  console.log("PASS #162 Ctrl+wheel zoom, scroll anchor, large previews and per-folder reset");
  const names = fs.readdirSync(mixed).sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()));
  // Fit the mixed-format fixture in the virtualized viewport.
  await page.locator(".folder-grid").hover({ position: { x: 30, y: 30 } });
  await zoomGrid(100);
  await zoomGrid(100);
  assert.equal(await cards.count(), names.length);
  await page.waitForFunction(count => [...document.querySelectorAll(".thumb-card img")]
    .filter(img => img.naturalWidth).length === count, names.length - 1);
  assert.equal(await page.locator(".thumb-error").count(), 1);
  const transparent = await page.locator('img[alt="square.PnG"]').evaluate(img => {
    const context = document.createElement("canvas").getContext("2d");
    context.drawImage(img, 0, 0);
    return [context.getImageData(0, 0, 1, 1).data[3], context.getImageData(16, 16, 1, 1).data[3]];
  });
  assert.deepEqual(transparent, [0, 255]);
  await cards.first().dblclick();
  async function checkViewer(name) {
    await page.waitForFunction(name =>
      document.querySelector(".viewer-filename")?.textContent === name &&
      (name === "broken.png" || !!document.querySelector(".viewer-zoom")), name);
    if (name === "broken.png") await page.getByText("Image cannot be decoded.").waitFor();
  }
  // Verify rendered pixels after the viewer has painted the new image.
  async function viewerIsRed(dx = 0, dy = 0) {
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    const box = await page.locator(".jpeg-viewer canvas").boundingBox();
    return app.evaluate(async ({ BrowserWindow }, rect) => {
      const image = await BrowserWindow.getAllWindows()[0].webContents.capturePage(rect);
      const [blue, green, red] = image.toBitmap();
      return red > 200 && green < 120 && blue < 100;
    }, { x: Math.floor(box.x + box.width / 2 + dx), y: Math.floor(box.y + box.height / 2 + dy), width: 2, height: 2 });
  }
  for (const name of names) {
    if (name !== names[0]) await key("ArrowRight");
    await checkViewer(name);
    if (name.startsWith("square.")) {
      assert(await viewerIsRed(), name);
      const ext = path.extname(name).slice(1).toLowerCase();
      const mime = { ico: "x-icon", cur: "x-icon", svg: "svg+xml" }[ext] ?? ext;
      // Chromium may omit custom protocol responses from Playwright's network events.
      const contentType = await page.evaluate(async file => {
        const url = await window.amba.invoke("read_image_url", { path: file });
        const response = await fetch(url);
        if (!response.ok) throw Error("Image request failed: " + response.status);
        return response.headers.get("content-type");
      }, path.join(mixed, name));
      assert.equal(contentType, "image/" + mime, name);
    }
  }
  const viewerButton = name => page.locator(".viewer-toolbar").getByRole("button", { name, exact: true });
  for (const name of ["Previous", "Next", "Zoom in", "Zoom out", "Fit"]) {
    const button = viewerButton(name);
    assert.equal(await button.getAttribute("title"), name);
    assert(await button.locator("svg").isVisible());
    assert.equal(await button.textContent(), "");
  }
  assert(await viewerButton("Next").isDisabled());
  await viewerButton("Previous").click();
  await checkViewer(names.at(-2));
  await viewerButton("Next").click();
  await checkViewer(names.at(-1));
  await key("ArrowLeft");
  await checkViewer("square.svg");
  await page.locator('.tree-label[title="square.PnG"]').click();
  await checkViewer("square.PnG");
  const zoom = page.locator(".viewer-zoom");
  const fitted = await zoom.textContent();
  await viewerButton("Zoom in").click();
  assert(parseInt(await zoom.textContent()) > parseInt(fitted));
  await viewerButton("Fit").click();
  assert.equal(await zoom.textContent(), fitted);
  await viewerButton("Zoom out").click();
  assert(parseInt(await zoom.textContent()) < parseInt(fitted));
  await viewerButton("Fit").click();
  assert.equal(await zoom.textContent(), fitted);
  await address.fill(path.join(mixed, "square.Avif"));
  await address.press("Enter");
  await checkViewer("square.Avif");
  assert.equal(await address.inputValue(), mixed);
  await key("Escape");
  console.log("PASS #150 mixed image thumbnails, transparency, navigation and corrupt file recovery");
  const editDir = folder("landscape.jpg", "landscape.xmp");
  const sidecar = path.join(editDir, "landscape.crop.amba");
  const output = path.join(editDir, "landscape.crop.jpg");
  const originals = ["landscape.jpg", "landscape.xmp"].map(name => path.join(editDir, name));
  fs.writeFileSync(originals[1], fs.readFileSync(originals[1], "utf8").replace(
    '<rdf:Description ', '<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:description="Берег &amp; море" ',
  ));
  const beforeEdit = originals.map(file => fs.readFileSync(file));
  await navigate(editDir);
  await cards.first().dblclick();
  const openEdit = page.getByRole("button", { name: "Edit", exact: true });
  const editDialog = page.getByRole("dialog", { name: "Edit", exact: true });
  const input = editDialog.getByRole("combobox", { name: "Input" });
  const aspect = editDialog.getByRole("combobox", { name: "Aspect" });
  const profile = editDialog.getByRole("textbox", { name: "Profile" });
  const menuEdit = page.locator(".context-menu").getByRole("button", { name: "Edit", exact: true });
  const menuButton = name => page.locator(".context-menu").getByRole("button", { name, exact: true });
  async function checkMenu(visible, absent) {
    await page.locator(".context-menu").waitFor();
    assert.equal(await page.locator(".context-menu button:disabled").count(), 0);
    for (const name of visible) assert(await menuButton(name).isVisible(), "Missing " + name);
    for (const name of absent) assert.equal(await menuButton(name).count(), 0, "Unexpected " + name);
  }
  async function editFromMenu(target, expectedInput, expectedProfile) {
    await target.click({ button: "right" });
    await menuEdit.click();
    await editDialog.waitFor();
    assert.equal(path.basename(await input.inputValue()), expectedInput);
    assert.equal(await profile.inputValue(), expectedProfile);
  }
  const frame = editDialog.locator(".crop-frame");
  const saveButton = editDialog.getByRole("button", { name: "Save", exact: true });
  await openEdit.click();
  await editDialog.getByRole("button", { name: "Rotate right 90°" }).click();
  await key("Escape");
  await editDialog.waitFor({ state: "hidden" });
  assert(!fs.existsSync(sidecar));
  assert(!fs.existsSync(path.join(editDir, "landscape.amba")));
  assert(!fs.existsSync(output));
  await openEdit.click();
  await editDialog.getByRole("button", { name: "Rotate right 90°" }).click();
  await aspect.selectOption("1:1");
  await editDialog.getByRole("slider").press("ArrowRight");
  await editDialog.getByText("0.1°", { exact: true }).waitFor();
  const handle = await frame.locator('[data-handle="se"]').boundingBox();
  const startCrop = await frame.boundingBox();
  await page.mouse.move(handle.x + 10, handle.y + 10);
  await page.mouse.down();
  await page.mouse.move(handle.x - 25, handle.y - 25, { steps: 4 });
  await page.mouse.up();
  const cropped = await frame.boundingBox();
  assert(cropped.width < startCrop.width - 20);
  assert(Math.abs(cropped.width - cropped.height) < 1);
  await frame.click();
  await key("Enter");
  assert(await editDialog.isVisible());
  assert(!fs.existsSync(sidecar));
  assert(!fs.existsSync(path.join(editDir, "landscape.amba")));
  assert(!fs.existsSync(output));
  await saveButton.click();
  await checkViewer("landscape.crop.jpg");
  const savedYaml = fs.readFileSync(sidecar, "utf8");
  const savedImage = fs.readFileSync(output);
  const exportInfo = page.locator(".info-pane");
  await exportInfo.getByText(/30\.00000° N/).waitFor();
  await exportInfo.getByText("Берег & море", { exact: true }).first().waitFor();
  assert(savedImage.includes(Buffer.from("TestCamera")));
  assert(savedImage.includes(Buffer.from("Берег &amp; море")));
  assert(!fs.existsSync(path.join(editDir, "landscape.crop.xmp")));
  console.log("PASS Edit embeds camera data, GPS and a Unicode caption in the exported JPEG");
  assert.match(savedYaml, /degrees: 90\.1/);
  assert.match(savedYaml, /crop\.jpg:/);
  await page.locator('.tree-label[title="landscape.jpg"]').click();
  await checkViewer("landscape.jpg");
  await openEdit.click();
  assert.equal(await aspect.inputValue(), "1:1");
  // The dialog opens before the first ResizeObserver layout of its canvas.
  await page.waitForFunction(expected => {
    const rect = document.querySelector(".crop-frame")?.getBoundingClientRect();
    return rect && Math.abs(rect.width - expected.width) < 1 && Math.abs(rect.height - expected.height) < 1;
  }, cropped);
  await editDialog.getByRole("button", { name: "Reset" }).click();
  assert(await saveButton.isDisabled());
  await editDialog.getByRole("button", { name: "Cancel" }).click();
  await editDialog.waitFor({ state: "hidden" });
  assert.equal(fs.readFileSync(sidecar, "utf8"), savedYaml);
  assert.deepEqual(fs.readFileSync(output), savedImage);
  await openEdit.click();
  // Simulate an external write only after the editor has read its revision.
  await editDialog.waitFor();
  const external = "version: 1\nrecipes: {web: {source: jpg}}\n";
  fs.writeFileSync(sidecar, external);
  await editDialog.getByRole("button", { name: "Rotate left 90°" }).click();
  await saveButton.click();
  await editDialog.getByText(/file changed/i).waitFor();
  assert.equal(fs.readFileSync(sidecar, "utf8"), external);
  assert.deepEqual(fs.readFileSync(output), savedImage);
  await editDialog.getByRole("button", { name: "Cancel" }).click();
  assert.deepEqual(originals.map(file => fs.readFileSync(file)), beforeEdit);
  await key("Escape");
  console.log("PASS #153 cancel, rotate, straighten, resize, save, reopen, reset and protect concurrent edits");

  {
    const exportDir = folder("DSC01260.ARW", "DSC01260.ARW.jpg");
    const source = path.join(exportDir, "DSC01260.ARW.jpg");
    const jpeg = path.join(exportDir, "DSC01260.crop.jpg");
    const savedRecipe = path.join(exportDir, "DSC01260.crop.amba");
    const splitImage = await page.evaluate(() => {
      const canvas = document.createElement("canvas");
      canvas.width = 640;
      canvas.height = 360;
      const context = canvas.getContext("2d");
      context.fillStyle = "red";
      context.fillRect(0, 0, 320, 360);
      context.fillStyle = "blue";
      context.fillRect(320, 0, 320, 360);
      // The first (square) export loses this strip. Only the original can restore it.
      context.fillStyle = "lime";
      context.fillRect(0, 0, 60, 360);
      return canvas.toDataURL("image/jpeg").split(",")[1];
    });
    fs.writeFileSync(source, Buffer.from(splitImage, "base64"));
    await navigate(exportDir);
    await cards.first().dblclick();
    await checkViewer("DSC01260.ARW.jpg");
    await openEdit.click();
    assert(await saveButton.isDisabled());
    await editDialog.getByRole("button", { name: "Rotate right 90°" }).click();
    await aspect.selectOption("1:1");
    await saveButton.click();
    await checkViewer("DSC01260.crop.jpg");
    // The rotated export is red above center. The source is red on the left.
    async function checkSplit(rotated) {
      const samples = await Promise.all([viewerIsRed(30, -30), viewerIsRed(-30, 30)]);
      assert.deepEqual(samples, [rotated, !rotated]);
    }
    await checkSplit(true);
    const firstRecipe = fs.readFileSync(savedRecipe, "utf8");
    assert.match(firstRecipe, /version: 2/);
    assert(!fs.existsSync(path.join(exportDir, "DSC01260.amba")));
    assert.match(firstRecipe, /source: ARW\.jpg/);
    assert.match(firstRecipe, /crop\.jpg:/);
    assert(!firstRecipe.includes("viewer."));
    const rendered = fs.readFileSync(jpeg);
    assert.deepEqual([...rendered.subarray(0, 2)], [255, 216]);
    const pixels = await app.evaluate(({ nativeImage }, file) => {
      const image = nativeImage.createFromPath(file);
      const { width, height } = image.getSize();
      const data = image.toBitmap();
      const sample = y => [...data.subarray((y * width + 100) * 4, (y * width + 100) * 4 + 3)];
      return { width, height, top: sample(20), bottom: sample(340) };
    }, jpeg);
    assert.equal(pixels.width, 360);
    assert.equal(pixels.height, 360);
    assert(pixels.top[2] > 220 && pixels.bottom[0] > 220);
    // Rebuild a missing export from the recipe alone, including outside a display session.
    const renderDir = folder();
    const settings = path.join(renderDir, "Õhtu #1.crop.amba");
    const result = path.join(renderDir, "Õhtu #1.crop.jpg");
    fs.copyFileSync(source, path.join(renderDir, "Õhtu #1.ARW.jpg"));
    const yaml = "# keep this comment\n" + firstRecipe;
    fs.writeFileSync(settings, yaml);
    const cliEnv = { ...env };
    if (process.platform === "linux") delete cliEnv.DISPLAY;
    const render = (...args) => spawnSync(packaged || electron, [
      ...(packaged ? [] : [process.cwd()]), ...flags.filter(arg => !arg.startsWith("--ozone-platform")),
      "--user-data-dir=" + path.join(root, "render-profile"), ...args, "--", path.basename(settings),
    ], { env: cliEnv, cwd: renderDir, timeout: 20000, encoding: "utf8" });
    const cli = render();
    assert.equal(cli.status, 0, cli.stderr);
    assert(cli.stdout.includes(path.basename(result)));
    const cliJpeg = fs.readFileSync(result);
    const conflict = render();
    assert.equal(conflict.status, 1);
    assert.match(conflict.stderr, /--force/);
    assert.deepEqual(fs.readFileSync(result), cliJpeg);
    // Conflicting .jpeg siblings are covered in the Rust recipe tests.
    fs.unlinkSync(result);
    fs.writeFileSync(settings, yaml.replace("640", "641"));
    const stale = render();
    assert.equal(stale.status, 1);
    assert.match(stale.stderr, /dimensions changed/);
    assert(!fs.existsSync(result));
    fs.writeFileSync(settings, yaml);
    await navigate(renderDir);
    await cards.first().dblclick();
    const recipeRow = page.locator('.tree-label[title="Õhtu #1.crop.amba"]');
    const renderButton = page.getByRole("button", { name: "Render JPG", exact: true });
    async function openRecipeMenu() {
      if (process.platform === "darwin") await recipeRow.click({ button: "right" });
      else await key("Shift+F10");
      await renderButton.waitFor();
    }
    await recipeRow.click();
    await openRecipeMenu();
    await checkMenu(["Render JPG"], ["Edit", "Set position", "New folder", "Paste"]);
    await key("ArrowDown");
    assert(await page.locator(".context-menu .open-with:focus").count());
    await key("Escape");
    assert(await recipeRow.evaluate(el => el === document.activeElement));
    await openRecipeMenu();
    await key("ArrowDown");
    await key("ArrowDown");
    assert(await renderButton.evaluate(el => el === document.activeElement));
    await key("Enter");
    await checkViewer("Õhtu #1.crop.jpg");
    await checkSplit(true);
    assert.deepEqual(fs.readFileSync(result), rendered);
    assert.equal(fs.readFileSync(settings, "utf8"), yaml);
    await app.evaluate(({ dialog }) => {
      globalThis.prevPrompt = dialog.showMessageBox;
      dialog.showMessageBox = async (_window, options) => {
        globalThis.renderPrompt = options.message;
        return { response: 1 };
      };
    });
    await recipeRow.dblclick();
    await page.locator(".text-viewer code").click({ button: "right" });
    await page.getByRole("button", { name: "Render JPG", exact: true }).click();
    await checkViewer("Õhtu #1.crop.jpg");
    assert.equal(await app.evaluate(() => globalThis.renderPrompt), "Replace Õhtu #1.crop.jpg?");
    assert.equal(fs.readFileSync(settings, "utf8"), yaml);
    const angled = JSON.stringify({ version: 2, recipes: { "crop.jpeg": {
      source: "ARW.jpg", size: [640, 360], steps: [
        { op: "rotate", degrees: 5 },
        { op: "crop", aspectRatio: "free", x: 200, y: 90, width: 211.45, height: 115.7 },
      ],
    } } });
    fs.writeFileSync(settings, angled);
    // Hold the response so the user can start another edit before the
    // background render completes, independent of CPU and fixture size.
    await app.evaluate(({ dialog }) => {
      globalThis.promptReady = new Promise((ready, reject) => {
        const timer = setTimeout(() => reject(new Error("Missing replacement prompt")), 10000);
        dialog.showMessageBox = () => new Promise(resolve => {
          clearTimeout(timer);
          globalThis.finishRender = () => resolve({ response: 1 });
          ready();
        });
      });
    });
    await recipeRow.click({ button: "right" });
    await renderButton.click();
    await app.evaluate(() => globalThis.promptReady);
    await page.locator('.tree-label[title="Õhtu #1.ARW.jpg"]').click();
    await checkViewer("Õhtu #1.ARW.jpg");
    await openEdit.click();
    await aspect.selectOption("1:1");
    await profile.fill("unfinished");
    await app.evaluate(() => globalThis.finishRender());
    await page.locator(".status-text").filter({ hasText: "Saved Õhtu #1.crop.jpg" }).waitFor();
    assert.equal(await profile.inputValue(), "unfinished");
    assert.equal(await aspect.inputValue(), "1:1");
    assert(await profile.evaluate(el => el === document.activeElement));
    await key("Escape");
    await checkViewer("Õhtu #1.ARW.jpg");
    console.log("PASS #154 background render preserves Edit and #159 keyboard menu targets the settings");
    await app.evaluate(({ dialog }) => { dialog.showMessageBox = globalThis.prevPrompt; });
    const angledJpeg = fs.readFileSync(result);
    assert(!angledJpeg.equals(cliJpeg));
    // Exercise --force, uppercase pairing and pixel parity in one rebuild.
    const upperResult = result.replace(/\.jpg$/, ".JPG");
    fs.renameSync(result, upperResult);
    fs.writeFileSync(upperResult, cliJpeg);
    const forced = render("--force");
    assert.equal(forced.status, 0, forced.stderr);
    assert.deepEqual(fs.readFileSync(upperResult), angledJpeg);
    assert.equal(fs.readdirSync(renderDir).filter(name => /\.crop\.jpg$/i.test(name)).length, 1);
    assert.equal(fs.readFileSync(settings, "utf8"), angled);
    console.log("PASS #157 CLI replacement respects paired extensions and #160 rotated exports match");
    await key("Escape");
    await navigate(exportDir);
    await page.locator('img[alt="DSC01260.crop.jpg"]').dblclick();
    await checkViewer("DSC01260.crop.jpg");
    for (const original of ["DSC01260.ARW", "DSC01260.ARW.jpg"]) {
      await page.locator(`.tree-label[title="${original}"]`).click();
      await checkViewer("DSC01260.ARW.jpg");
    }
    await checkSplit(false);
    await page.locator('.tree-label[title="DSC01260.crop.jpg"]').click();
    await checkViewer("DSC01260.crop.jpg");
    await checkSplit(true);
    await openEdit.click();
    assert.equal(path.basename(await input.inputValue()), "DSC01260.ARW.jpg");
    await editDialog.getByText("DSC01260.crop.jpg", { exact: true }).waitFor();
    assert.equal(await profile.inputValue(), "crop");
    assert.equal(await aspect.inputValue(), "1:1");
    await aspect.selectOption("original");
    await editDialog.getByText("360 × 640 px").waitFor();
    await app.evaluate(({ dialog }) => {
      globalThis.originalMessageBox = dialog.showMessageBox;
      dialog.showMessageBox = async (_window, options) => {
        globalThis.cropPrompt = options.message;
        return { response: 0 };
      };
    });
    await saveButton.click();
    await page.waitForFunction(() => document.querySelector(".crop-save:enabled"));
    assert.equal(await app.evaluate(() => globalThis.cropPrompt), "Replace DSC01260.crop.jpg?");
    assert.deepEqual(fs.readFileSync(jpeg), rendered);
    assert.equal(fs.readFileSync(savedRecipe, "utf8"), firstRecipe);
    assert(await editDialog.isVisible());
    await app.evaluate(({ dialog }) => { dialog.showMessageBox = async () => ({ response: 1 }); });
    await saveButton.click();
    await checkViewer("DSC01260.crop.jpg");
    await checkSplit(true);
    assert.match(fs.readFileSync(savedRecipe, "utf8"), /aspectRatio: original/);
    await app.evaluate(({ dialog }) => { dialog.showMessageBox = globalThis.originalMessageBox; });
    const replaced = await app.evaluate(({ nativeImage }, file) => {
      const image = nativeImage.createFromPath(file);
      return { ...image.getSize(), green: image.toBitmap()[(20 * 360 + 100) * 4 + 1] };
    }, jpeg);
    assert.equal(replaced.width, 360);
    assert.equal(replaced.height, 640);
    assert(replaced.green > 220);
    assert.deepEqual(fs.readdirSync(exportDir).sort(), [
      "DSC01260.ARW", "DSC01260.ARW.jpg", "DSC01260.crop.amba", "DSC01260.crop.jpg",
    ]);
    await openEdit.click();
    await editDialog.getByText("360 × 640 px").waitFor();
    assert.equal(await aspect.inputValue(), "original");
    await key("Escape");
    await checkViewer("DSC01260.crop.jpg");
    assert.equal(fs.readFileSync(source).toString("base64"), splitImage);
    await key("Escape");
    await page.locator('img[alt="DSC01260.crop.jpg"]').waitFor();
    await page.locator('img[alt="DSC01260.ARW.jpg"]').dblclick();
    await checkViewer("DSC01260.ARW.jpg");
    await checkSplit(false);
    await key("Escape");
    console.log("PASS #153 re-editing a crop restores original pixels, updates one pair and preserves RAW and JPEG views");
  }

  {
    const dir = folder("A.v1.ARW", "A.v1.ARW.jpeg");
    await navigate(dir);
    await editFromMenu(cards.first(), "A.v1.ARW.jpeg", "crop");
    await aspect.selectOption("1:1");
    await profile.fill("../test");
    assert(await saveButton.isDisabled());
    await profile.fill("square");
    await editDialog.getByText("A.v1.square.jpg", { exact: true }).waitFor();
    await saveButton.click();
    await checkViewer("A.v1.square.jpg");
    const settings = fs.readFileSync(path.join(dir, "A.v1.square.amba"), "utf8");
    assert.match(settings, /square\.jpg:/);
    assert.match(settings, /source: ARW\.jpeg/);
    const square = fs.readFileSync(path.join(dir, "A.v1.square.jpg"));
    const squareRow = page.locator('.tree-label[title="A.v1.square.jpg"]');
    await editFromMenu(squareRow, "A.v1.ARW.jpeg", "square");
    await profile.fill("detail.print");
    await aspect.selectOption("3:2");
    await editDialog.getByText("A.v1.detail.print.jpg", { exact: true }).waitFor();
    await editDialog.getByText("Settings · A.v1.detail.print.amba").waitFor();
    await saveButton.click();
    await checkViewer("A.v1.detail.print.jpg");
    await key("Escape");
    await editFromMenu(page.locator('img[alt="A.v1.detail.print.jpg"]'), "A.v1.ARW.jpeg", "detail.print");
    assert.equal(await aspect.inputValue(), "3:2");
    await profile.fill("square");
    await saveButton.click();
    await editDialog.getByText(/already exists/).waitFor();
    await profile.fill("another");
    assert.equal(await editDialog.getByRole("alert").count(), 0);
    await key("Escape");
    assert.equal(fs.readFileSync(path.join(dir, "A.v1.square.amba"), "utf8"), settings);
    assert.deepEqual(fs.readFileSync(path.join(dir, "A.v1.square.jpg")), square);
    assert.deepEqual(fs.readdirSync(dir).sort(), [
      "A.v1.ARW", "A.v1.ARW.jpeg", "A.v1.detail.print.amba", "A.v1.detail.print.jpg",
      "A.v1.square.amba", "A.v1.square.jpg",
    ]);
    await key("Escape");
    await editFromMenu(page.locator('.tree-label[title="A.v1.ARW"]'), "A.v1.ARW.jpeg", "crop");
    await key("Escape");
    await checkViewer("A.v1.ARW.jpeg");
    await key("Escape");
    assert(!fs.existsSync(path.join(dir, "A.v1.crop.amba")));
    console.log("PASS #153 Edit from grid and tree follows RAW previews and preserves named export profiles");
  }

  {
    const dir = folder("A.ARW", "A.ARW.jpg", "A.JPG", "A.web.jpeg", "A.xmp", "B.JPG");
    const camera = path.join(dir, "A.JPG");
    const red = await page.evaluate(() => {
      const canvas = document.createElement("canvas");
      canvas.width = 320;
      canvas.height = 180;
      const ctx = canvas.getContext("2d");
      ctx.fillStyle = "red";
      ctx.fillRect(0, 0, canvas.width, canvas.height);
      return canvas.toDataURL("image/jpeg").split(",")[1];
    });
    fs.writeFileSync(camera, Buffer.from(red, "base64"));
    await navigate(dir);
    await page.locator('img[alt="A.ARW.jpg"]').dblclick();
    await checkViewer("A.ARW.jpg");
    await openEdit.click();
    assert.equal(await profile.inputValue(), "crop");
    assert.equal(await input.inputValue(), path.join(dir, "A.ARW.jpg"));
    assert.deepEqual((await input.locator("option").allTextContents()).sort(), ["A.ARW.jpg", "A.JPG", "A.web.jpeg"]);
    await aspect.selectOption("1:1");
    await profile.fill("detail.print");
    await input.selectOption({ label: "A.JPG" });
    await editDialog.getByText("180 × 180 px").waitFor();
    assert.equal(await profile.inputValue(), "detail.print");
    assert(await viewerIsRed());
    await input.selectOption({ label: "A.web.jpeg" });
    await editDialog.getByText("360 × 360 px").waitFor();
    assert.equal(await aspect.inputValue(), "1:1");
    assert(!(await viewerIsRed()));
    await input.selectOption({ label: "A.JPG" });
    await editDialog.getByText("180 × 180 px").waitFor();
    await saveButton.click();
    await checkViewer("A.detail.print.jpg");
    assert(await viewerIsRed());
    assert.match(fs.readFileSync(path.join(dir, "A.detail.print.amba"), "utf8"), /source: JPG/);
    await openEdit.click();
    assert.equal(await input.inputValue(), camera);
    assert.equal(await profile.inputValue(), "detail.print");
    assert.deepEqual((await input.locator("option").allTextContents()).sort(), ["A.ARW.jpg", "A.JPG", "A.web.jpeg"]);
    await input.selectOption({ label: "A.ARW.jpg" });
    await editDialog.getByText("360 × 360 px").waitFor();
    await key("Escape");
    await checkViewer("A.detail.print.jpg");
    assert(await viewerIsRed());
    assert.match(fs.readFileSync(path.join(dir, "A.detail.print.amba"), "utf8"), /source: JPG/);
    await key("Escape");
    console.log("PASS #153 Input switches JPEGs within a photoshot and keeps the selected profile and framing");
  }

  {
    const dir = folder("DSC01261.ARW", "DSC01261.ARW.jpg", "DSC01261.xmp",
      "DSC01261.crop.jpg", "DSC01261.crop1.jpg");
    for (const profile of ["crop", "crop1"]) {
      fs.writeFileSync(path.join(dir, `DSC01261.${profile}.amba`), "version: 2\n");
    }
    await navigate(dir);
    const shot = page.locator('.tree-shot[title="DSC01261"]');
    await shot.click();
    await checkViewer("DSC01261.ARW.jpg");
    assert.equal(await shot.getAttribute("aria-expanded"), "true");
    assert(await shot.evaluate(button => button.classList.contains("selected")));
    await page.locator('.tree-label[title="DSC01261.crop.jpg"]').click();
    await checkViewer("DSC01261.crop.jpg");
    await shot.click();
    await checkViewer("DSC01261.ARW.jpg");
    assert.equal(await shot.getAttribute("aria-expanded"), "false");
    assert(await shot.evaluate(button => button.classList.contains("selected")));
    await shot.click();
    await checkViewer("DSC01261.ARW.jpg");
    assert.equal(await page.locator(".file-tree").getByRole("button", { name: "DSC01261", exact: true }).count(), 1);
    assert.equal(await shot.locator("+ .tree-list .tree-label").count(), 7);
    const pairs = page.locator(".tree-export");
    assert.equal(await pairs.count(), 2);
    for (const [i, profile] of ["crop", "crop1"].entries()) {
      const base = `DSC01261.${profile}`;
      assert.deepEqual(await pairs.nth(i).locator(".tree-label").allTextContents(),
        [base + ".jpg", base + ".amba"]);
    }
    const settings = page.locator('.tree-label[title="DSC01261.crop.amba"]');
    const result = page.locator('.tree-label[title="DSC01261.crop.jpg"]');
    await result.click();
    await checkViewer("DSC01261.crop.jpg");
    await key("ArrowDown");
    await page.locator(".text-viewer code").waitFor();
    assert.equal(await page.locator(".viewer-filename").textContent(), "DSC01261.crop.amba");
    await key("ArrowUp");
    await checkViewer("DSC01261.crop.jpg");
    await pairs.first().getByRole("button", { name: "Hide DSC01261.crop.amba" }).click();
    assert.equal(await settings.count(), 0);
    assert(await result.isVisible());
    assert.equal(await pairs.last().locator(".tree-label").count(), 2);
    await checkViewer("DSC01261.crop.jpg");
    await address.fill(path.join(dir, "DSC01261.crop.amba"));
    await address.press("Enter");
    await page.locator(".text-viewer code").waitFor();
    await settings.waitFor();
    await page.getByRole("button", { name: "Folders", exact: true }).click();
    assert.equal(await pairs.count(), 0);
    assert(await settings.isVisible() && await result.isVisible());
    await page.getByRole("button", { name: "Shots", exact: true }).click();
    await key("Escape");
    console.log("PASS Shots nests export settings under each JPEG and Folders stays flat");
  }

  const treeFolder = folder("sample.jpg", "sample.xmp", ".hidden.jpg");
  const fileManagerLabel = process.platform === "win32" ? "Open in Explorer"
    : process.platform === "darwin" ? "Open in Finder" : "Open in File Manager";
  const fileManagerButton = page.getByRole("button", { name: fileManagerLabel, exact: true });
  await navigate(treeFolder);
  assert.equal(await cards.count(), 1);
  // Capture the OS handoff without launching a real application on the test machine.
  async function checkOpenPath(button, expected, { error = "", reveal = false } = {}) {
    await app.evaluate(({ shell }, error) => {
      globalThis.openedPath = new Promise(resolve => {
        shell.openPath = async path => {
          resolve({ path, reveal: false });
          return error;
        };
        shell.showItemInFolder = path => resolve({ path, reveal: true });
      });
    }, error);
    await button.click();
    await page.locator(".context-menu").waitFor({ state: "detached" });
    const opened = await Promise.race([
      app.evaluate(() => globalThis.openedPath),
      new Promise(resolve => setTimeout(resolve, 5000).unref()),
    ]);
    assert.deepEqual(opened, { path: expected, reveal });
  }
  async function checkOpen(target, file, reveal = false) {
    await target.click({ button: "right" });
    const menu = page.locator(".context-menu");
    await menu.getByRole("button", { name: "Open with…", exact: true }).waitFor();
    if (file.endsWith(".xmp")) await checkMenu(["Open with…"], ["Edit", "Set position", "New folder", "Paste"]);
    assert.equal(await menu.locator(".open-file-name").textContent(), file);
    const button = reveal ? fileManagerButton : menu.getByRole("button", { name: "Open", exact: true });
    await checkOpenPath(button, path.join(treeFolder, file), { reveal });
  }
  await checkOpen(cards.first(), "sample.jpg");
  await options.click();
  assert.equal(await hidden.getAttribute("aria-checked"), "false");
  await hidden.click();
  await cards.nth(1).waitFor();
  await options.click();
  assert.equal(await hidden.getAttribute("aria-checked"), "true");
  await hidden.click();
  await cards.nth(1).waitFor({ state: "detached" });
  await cards.first().dblclick();
  const viewer = page.locator(".jpeg-viewer");
  await viewer.waitFor();
  await page.locator(".tree-shot[aria-expanded=true]").first().waitFor();
  await checkOpen(viewer, "sample.jpg", true);
  await page.locator('.tree-label[title="sample.xmp"]').click();
  await checkOpen(page.locator('.tree-label[title="sample.xmp"]'), "sample.xmp");
  const textViewer = page.locator(".text-viewer");
  const code = textViewer.locator("code");
  await code.locator(".hljs-attr").first().waitFor();
  assert.equal(await code.textContent(), fs.readFileSync(path.join(treeFolder, "sample.xmp"), "utf8"));
  assert.equal(await page.locator(".viewer-filename").textContent(), "sample.xmp");
  await textViewer.getByRole("button", { name: "Open with…" }).waitFor();
  await checkOpen(textViewer.locator("pre"), "sample.xmp", true);
  await page.locator('.tree-label[title="sample.jpg"]').click();
  await checkViewer("sample.jpg");
  console.log("PASS gallery, viewer and tree files open in the default app or are revealed in the file manager");
  await options.click();
  await hidden.focus();
  await key("Escape");
  await hidden.waitFor({ state: "hidden" });
  assert(await viewer.isVisible());
  const network = page.getByRole("button", { name: "Network", exact: true });
  assert.equal(await network.getAttribute("aria-expanded"), "false");
  await network.click();
  assert.equal(await network.getAttribute("aria-expanded"), "true");
  assert(await viewer.isVisible());
  await options.click();
  await page.getByRole("menuitem", { name: "Collapse all" }).click();
  assert.equal(await network.getAttribute("aria-expanded"), "false");
  assert.equal(await page.getByLabel("Collapse folder").count(), 0);
  assert(await viewer.isVisible());
  assert.equal(await address.inputValue(), treeFolder);
  await key("Escape");
  console.log("PASS file tree options and viewer selection");

  {
    const dir = folder("A.ARW.jpg");
    const recipe = path.join(dir, "A.square.amba");
    const source = `version: 2
recipes:
  square.jpg:
    source: ARW.jpg
    size: [640, 360]
    steps:
      - op: rotate
        degrees: 90
      - op: crop
        aspectRatio: "1:1"
        x: 0
        y: 140
        width: 360
        height: 360
`;
    fs.writeFileSync(recipe, source);
    await navigate(dir);
    await page.getByRole("button", { name: "Folders", exact: true }).click();
    await page.locator('.tree-label[title="A.square.amba"]').dblclick();
    await code.locator(".hljs-number").first().waitFor();
    assert.equal(await code.textContent(), source);
    assert.equal(await textViewer.locator("textarea, [contenteditable=true]").count(), 0);
    await textViewer.getByLabel("Wrap lines").uncheck();
    assert.equal(await textViewer.locator("pre.wrap").count(), 0);
    await code.click();
    await key("Control+a");
    assert.equal(await page.evaluate(() => getSelection().getRangeAt(0).toString()), source);
    await key("ControlOrMeta+c");
    const copied = await app.evaluate(({ clipboard }) => clipboard.readText());
    assert.equal(copied.replaceAll("\r\n", "\n").trimEnd(), source.trimEnd());
    const updated = source + "# Изменено <img src=x>\n";
    fs.writeFileSync(recipe, updated);
    await code.filter({ hasText: "Изменено" }).waitFor();
    assert.equal(await code.textContent(), updated);
    assert.equal(await code.locator("img").count(), 0);
    await key("Escape");
    await cards.first().waitFor();
    assert.equal(await cards.count(), 1);
    const notes = path.join(dir, "notes.txt");
    fs.writeFileSync(notes, "plain <text>");
    await address.fill(notes);
    await address.press("Enter");
    await code.waitFor();
    assert.equal(await code.textContent(), "plain <text>");
    await key("Escape");
    console.log("PASS read-only XML and YAML preview, selection, wrapping and external changes");
  }

  {
    const dir = folder("source.jpg");
    const destination = path.join(dir, "destination");
    fs.mkdirSync(destination);
    await navigate(dir);
    const subfolder = page.locator('.tree-label[title="destination"]');
    const background = page.locator(".folder-grid");
    const folderOnly = ["New folder", "Rename folder…"];
    const fileOnly = ["Open", "Open with…", "Edit", "Set position", "Render JPG"];
    await cards.first().click({ button: "right" });
    await checkMenu(["Edit", "Set position", "Copy"], ["New folder", "Paste", "Rename folder…"]);
    await key("Escape");
    await background.click({ button: "right", position: { x: 10, y: 245 } });
    await checkMenu(folderOnly, [...fileOnly, "Copy", "Cut", "Delete…", "Paste"]);
    await key("Escape");
    await cards.first().click({ button: "right" });
    await menuButton("Copy").click();
    await subfolder.click({ button: "right" });
    await menuButton("Paste").waitFor();
    await checkMenu([...folderOnly, "Paste"], fileOnly);
    await menuButton("Paste").click();
    await page.locator(".status-text").filter({ hasText: "Copied 1" }).waitFor();
    assert.deepEqual(fs.readFileSync(path.join(destination, "source.jpg")), fs.readFileSync(path.join(dir, "source.jpg")));
    assert.equal(await address.inputValue(), dir);
    await subfolder.click({ button: "right" });
    await menuButton("New folder").click();
    const input = page.locator("#rename-input");
    await input.fill("nested");
    await input.press("Enter");
    await input.waitFor({ state: "hidden" });
    assert(fs.statSync(path.join(destination, "nested")).isDirectory());
    assert.deepEqual(fs.readdirSync(dir).sort(), ["destination", "source.jpg"]);
    console.log("PASS file and folder menus hide inapplicable actions and target the clicked folder");
  }
  if (process.platform === "win32") {
    // Explorer moves the files without going through Amba's transfer controller.
    const source = folder("external.jpg", "external.xmp");
    const target = folder();
    await navigate(source);
    await cards.first().click();
    await key("Control+x");
    await page.getByText("1 item ready to move", { exact: true }).waitFor();
    await navigate(target);
    const effect = async () => (await readNativeClipboard("Preferred DropEffect"))[0];
    fs.renameSync(path.join(source, "external.jpg"), path.join(target, "external.jpg"));
    await cards.first().waitFor();
    assert.equal(await effect(), 2, "the sidecar has not moved yet");
    fs.renameSync(path.join(source, "external.xmp"), path.join(target, "external.xmp"));
    await page.waitForFunction(async () => (await window.amba.invoke("read_clipboard_files", {})).length === 0);
    // The clipboard watcher clears the native move effect asynchronously.
    const deadline = Date.now() + 3000;
    while ((await effect()) === 2 && Date.now() < deadline) await new Promise(resolve => setTimeout(resolve, 50));
    assert.equal(await effect(), undefined);
    await key("Control+v");
    await page.getByText("No files on the clipboard", { exact: true }).waitFor();
    assert.deepEqual(fs.readdirSync(target).sort(), ["external.jpg", "external.xmp"]);
    console.log("PASS Windows releases the cut after the full external move and a second paste is empty");

    // Publish Explorer's native clipboard formats from outside Amba. Only
    // the JPEG is selected, even though its XMP is in the same directory.
    const incoming = folder("incoming.jpg", "incoming.xmp");
    const jpeg = path.join(incoming, "incoming.jpg");
    const publish = spawnSync("powershell.exe", ["-NoProfile", "-STA", "-Command", `
      $ErrorActionPreference = 'Stop'
      Add-Type -AssemblyName System.Windows.Forms
      $data = [System.Windows.Forms.DataObject]::new()
      $files = [System.Collections.Specialized.StringCollection]::new()
      [void]$files.Add($env:AMBA_CLIPBOARD_JPEG)
      $data.SetFileDropList($files)
      $data.SetData("Preferred DropEffect", [IO.MemoryStream]::new([BitConverter]::GetBytes([uint32]2)))
      [Windows.Forms.Clipboard]::SetDataObject($data, $true)
    `], { env: { ...process.env, AMBA_CLIPBOARD_JPEG: jpeg }, encoding: "utf8", windowsHide: true, timeout: 10000 });
    assert.equal(publish.status, 0, publish.stderr);
    const original = fs.readFileSync(jpeg);
    await key("Control+v");
    await page.getByText("Moved 1 item", { exact: true }).waitFor();
    assert.deepEqual(fs.readdirSync(incoming), ["incoming.xmp"]);
    assert.deepEqual(fs.readFileSync(path.join(target, "incoming.jpg")), original);
    assert(!fs.existsSync(path.join(target, "incoming.xmp")));
    assert.equal(await effect(), undefined);
    await key("Control+v");
    await page.getByText("No files on the clipboard", { exact: true }).waitFor();
    console.log("PASS an external Windows cut moves only selected files and is consumed once");
  }
  const parent = folder("preview.jpg");
  const child = path.join(parent, "Фото & #1");
  fs.mkdirSync(child);
  await navigate(parent);
  const childRow = page.locator('.tree-label[title="Фото & #1"]');
  await cards.first().dblclick();
  await viewer.waitFor();
  await childRow.click({ button: "right" });
  await checkMenu(["New folder"], ["Set position", "Edit", "Open with…"]);
  await checkOpenPath(fileManagerButton, child);
  await page.locator(".folder-grid").click({ button: "right", position: { x: 10, y: 245 } });
  await checkOpenPath(fileManagerButton, parent);
  assert.equal(await address.inputValue(), parent);
  await cards.first().click({ modifiers: ["Control"] });
  assert.equal(await page.locator(".tree-item.selected").count(), 2);
  await childRow.click({ button: "right" });
  await checkOpenPath(fileManagerButton, child);
  await childRow.click({ button: "right" });
  await checkOpenPath(fileManagerButton, child, { error: "File manager unavailable" });
  await page.locator(".status-bar.error").filter({ hasText: "File manager unavailable" }).waitFor();
  assert.equal(await page.locator(".status-text").textContent(), `Could not open folder ${child}. File manager unavailable`);
  await childRow.click({ button: "right" });
  await fileManagerButton.waitFor();
  fs.rmdirSync(child);
  await fileManagerButton.click();
  await page.locator(".status-bar.error").filter({ hasText: "no longer accessible" }).waitFor();
  console.log("PASS #152 folder menu targets the clicked directory or grid background and reports failures");

  const treeParent = folder();
  const treeAlbum = path.join(treeParent, "album");
  fs.renameSync(folder("one.jpg", "one.xmp", "two.jpg", "two.xmp"), treeAlbum);
  const chatFolder = path.join(treeAlbum, "Chat & photos");
  fs.mkdirSync(chatFolder);
  fs.writeFileSync(path.join(chatFolder, "inside.txt"), "Folder context");
  for (let i = 0; i < 60; i++) fs.writeFileSync(path.join(treeAlbum, `z${i}.txt`), "");
  await navigate(treeAlbum);
  await page.getByRole("button", { name: "Folders", exact: true }).click();
  const row = name => page.locator(`.tree-label[title="${name}"]`);
  const ctrl = { modifiers: ["Control"] };
  const highlightedFiles = () => page.locator(".tree-item.selected .tree-label")
    .evaluateAll(rows => rows.map(row => row.title));
  async function checkChat(target, files, workspace = treeAlbum) {
    await app.evaluate(({ app, shell }) => {
      app.getApplicationNameForProtocol = () => "Codex";
      globalThis.chatLink = new Promise(resolve => {
        shell.openExternal = async url => resolve(url);
      });
    });
    await target.click({ button: "right" });
    const menu = page.getByRole("group", { name: "Open with AI" });
    await menu.getByRole("button", { name: "Open in Codex" }).click();
    await menu.waitFor({ state: "detached" });
    const link = new URL(await Promise.race([
      app.evaluate(() => globalThis.chatLink),
      new Promise(resolve => setTimeout(resolve, 5000).unref()),
    ]));
    assert.equal(link.searchParams.get("path"), workspace);
    const draft = link.searchParams.get("prompt");
    if (!files.length) assert.equal(draft, null);
    else assert.deepEqual(draft.trim().split("\n").slice(1).map(line => JSON.parse(line)),
      files.map(file => path.join(treeAlbum, file)));
  }
  await checkChat(row("album"), []);
  await row("one.xmp").click();
  await key("ArrowDown");
  assert.deepEqual(await highlightedFiles(), ["two.jpg"]);
  assert.equal(await page.locator(".tree-label:focus").getAttribute("title"), "two.jpg");
  await key("ArrowUp");
  assert.deepEqual(await highlightedFiles(), ["one.xmp"]);
  assert.equal(await page.locator(".tree-label:focus").getAttribute("title"), "one.xmp");
  console.log("PASS tree arrows move selection and focus between physical rows");
  await row("two.xmp").click(ctrl);
  assert.deepEqual(await highlightedFiles(), ["one.xmp", "two.xmp"]);
  assert.equal(await page.locator(".thumb-card.selected").count(), 2);
  if (process.platform === "win32") {
    await app.evaluate(({ clipboard }) => clipboard.writeText("previous clipboard owner"));
    await row("one.xmp").click({ button: "right" });
    await menuButton("Copy").click();
    await page.getByText("2 items ready to copy", { exact: true }).waitFor();
    // Read the native file drop from a separate process, outside Amba's paste path.
    function checkWindowsDrop(effect) {
      const probe = spawnSync("powershell.exe", ["-NoProfile", "-STA", "-Command", `
      $ErrorActionPreference = 'Stop'
      [Console]::OutputEncoding = [Text.Encoding]::UTF8
      Add-Type -AssemblyName System.Windows.Forms
      $data = [Windows.Forms.Clipboard]::GetDataObject()
      $effect = $data.GetData('Preferred DropEffect')
      @{ files = $data.GetData('FileDrop')
         dropEffect = [BitConverter]::ToUInt32($effect.ToArray(), 0)
         text = $data.GetDataPresent('UnicodeText') } | ConvertTo-Json -Compress
      `], { encoding: "utf8", windowsHide: true, timeout: 10000 });
      assert.equal(probe.status, 0, probe.stderr);
      const result = JSON.parse(probe.stdout.trim());
      assert.equal(result.text, false);
      assert.equal(result.dropEffect, effect);
      assert.deepEqual(result.files.sort(), ["one.xmp", "two.xmp"].map(name => path.join(treeAlbum, name)));
      for (const file of result.files) assert(fs.existsSync(file));
    }
    checkWindowsDrop(1);
    await key("Control+x");
    await page.getByText("2 items ready to move", { exact: true }).waitFor();
    checkWindowsDrop(2);
    await app.evaluate(({ clipboard }) => clipboard.writeText("a newer copy"));
    await key("Control+v");
    await page.getByText("No files on the clipboard", { exact: true }).waitFor();
    assert.equal(await app.evaluate(({ clipboard }) => clipboard.readText()), "a newer copy");
    console.log("PASS tree Copy and Ctrl+X publish Windows files and respect subsequent clipboard changes");
  }
  await row("one.xmp").click({ button: "right" });
  await checkOpenPath(fileManagerButton, path.join(treeAlbum, "one.xmp"), { reveal: true });
  await checkChat(row("two.xmp"), ["one.xmp", "two.xmp"]);
  console.log("PASS #151 AI chat uses the selected directory or both physical files");
  const chatRow = row(path.basename(chatFolder));
  await chatRow.click(ctrl);
  await checkChat(chatRow, ["one.xmp", "two.xmp"], chatFolder);
  await checkChat(row("one.xmp"), ["one.xmp", "two.xmp"], chatFolder);
  await chatRow.click(ctrl);
  console.log("PASS AI chat includes a folder and two files from either context menu");
  await row("two.xmp").click(ctrl);
  assert.deepEqual(await highlightedFiles(), ["one.xmp"]);
  console.log("PASS #124 Ctrl-selection keeps physical sidecars highlighted");
  await key("F2");
  const rename = page.locator("#rename-input");
  assert.equal(await rename.inputValue(), "one.xmp");
  await key("Escape");
  for (const [from, tab, target, preview] of [
    ["one.xmp", "Tab", "two.jpg", "two.jpg"],
    ["two.jpg", "Shift+Tab", "one.xmp", "one.xmp"],
  ]) {
    await row(from).click();
    await key(tab);
    assert.equal(await page.locator(".tree-label:focus").getAttribute("title"), target);
    await key("Enter");
    assert.equal(await page.locator(".viewer-filename").textContent(), preview);
    assert.deepEqual(await highlightedFiles(), [target]);
    await key("Escape");
  }
  console.log("PASS #125 Enter opens the focused file after Tab and Shift+Tab");
  async function checkDeletePreview(names) {
    await key("Delete");
    const dialog = page.locator(".delete-dialog");
    await dialog.waitFor();
    const paths = await dialog.locator("li").allTextContents();
    assert.deepEqual(paths.map(p => path.basename(p)).sort(), names);
    await key("Escape");
    await dialog.waitFor({ state: "detached" });
  }
  await checkDeletePreview(["one.xmp"]);
  await row("one.xmp").dblclick();
  await code.waitFor();
  await key("Escape");
  await checkDeletePreview(["one.xmp"]);
  await cards.first().dblclick();
  await viewer.waitFor();
  await key("Escape");
  await checkDeletePreview(["one.jpg", "one.xmp"]);
  console.log("PASS #128 preview retains the scope of tree and gallery commands");
  await key("Control+a");
  await page.getByRole("button", { name: "Shots", exact: true }).click();
  const selectedGroups = page.locator(".tree-shot.selected");
  assert.equal(await selectedGroups.count(), 2);
  await selectedGroups.first().click(ctrl);
  assert.equal(await selectedGroups.count(), 2);
  assert.deepEqual(await highlightedFiles(), []);
  await page.getByRole("button", { name: "Folders", exact: true }).click();
  console.log("PASS #126 expanding a selected shot preserves the heading selection");
  const currentFolderVisible = () => page.locator(".current-folder").evaluate(row => {
    const pane = row.closest(".pane-body").getBoundingClientRect();
    const bounds = row.getBoundingClientRect();
    return bounds.top >= pane.top - 1 && bounds.bottom <= pane.bottom + 1;
  });
  await row("z59.txt").click();
  assert.equal(await currentFolderVisible(), false);
  await key("Backspace");
  await page.waitForFunction(dir => document.querySelector(".address-input").value === dir, treeParent);
  assert(await currentFolderVisible());
  assert.equal(await page.locator(".tree-label:focus").getAttribute("title"), path.basename(treeParent));
  await key("F2");
  assert.equal(await rename.inputValue(), path.basename(treeParent));
  await key("Escape");
  console.log("PASS #123 F2 follows the remaining row and parent folder");
  await row("z59.txt").click();
  await page.waitForFunction(dir => document.querySelector(".address-input").value === dir, treeAlbum);
  await navigate(treeParent);
  assert(await currentFolderVisible());
  console.log("PASS #127 Backspace and Path reveal the current folder in a long tree");

  {
    // Also cover GNOME file URL escaping and clipboard cleanup on Linux.
    const stem = "Фото #1 %";
    const names = ["ARW", "ARW.jpg", "JPG", "xmp", "crop.jpg", "crop.amba", "JPG.xmp"].map(ext => stem + "." + ext);
    const [, processed, camera, , crop, settings] = names;
    const src = folder(...names);
    const branch = page.locator(".current-folder + .tree-list");
    const file = name => branch.locator(`.tree-label[title="${name}"]`);
    const shot = branch.locator(`.tree-shot[title="${stem}"]`);
    const shotsView = page.getByRole("button", { name: "Shots", exact: true });
    const foldersView = page.getByRole("button", { name: "Folders", exact: true });
    await navigate(src);
    await shotsView.click();
    const readCut = async () => Buffer.from(await readNativeClipboard("x-special/gnome-copied-files")).toString();
    async function checkCopy(expected) {
      // Consecutive copies can have the same status text. Wait for the new native paths.
      await page.waitForFunction(async files => {
        const paths = await window.amba.invoke("read_clipboard_files");
        return paths.length === files.length && files.every(file => paths.includes(file));
      }, expected.map(name => path.join(src, name)));
    }
    async function pasteSelection(expected, cut = false) {
      const dest = folder();
      await page.getByText(new RegExp("ready to " + (cut ? "move" : "copy"))).waitFor();
      if (!cut) {
        await checkCopy(expected);
      } else if (process.platform === "linux") {
        const urls = (await readCut()).split("\n");
        assert.equal(urls.shift(), "cut");
        assert.deepEqual(urls.sort(), expected.map(name => pathToFileURL(path.join(src, name)).href).sort());
      }
      await navigate(dest);
      await key("Control+v");
      await page.getByText(new RegExp((cut ? "Moved " : "Copied ") + expected.length + " item")).waitFor();
      assert.deepEqual(fs.readdirSync(dest).sort(), [...expected].sort());
      assert.deepEqual(fs.readdirSync(src).sort(), names.filter(name => !cut || !expected.includes(name)).sort());
      if (!cut) await navigate(src);
      else if (process.platform === "linux") assert.equal(await readCut(), "");
    }
    await shot.click({ button: "right" });
    await menuButton("Copy").click();
    await pasteSelection(names);
    if (await shot.getAttribute("aria-expanded") !== "true") await shot.click(ctrl);
    await file(camera).click({ button: "right" });
    await menuButton("Copy").click();
    await checkCopy([camera]);
    await file(processed).click();
    assert.deepEqual(await highlightedFiles(), [processed]);
    await key("Control+c");
    await checkCopy([processed]);
    await foldersView.click();
    await file(crop).click();
    await key("Control+c");
    await shotsView.click();
    await pasteSelection([crop]);
    if (await shot.getAttribute("aria-expanded") !== "true") await shot.click(ctrl);
    await file(crop).click();
    await key("Control+x");
    await pasteSelection([crop, settings], true);
    await foldersView.click();
    console.log("PASS clipboard follows the selected shot, physical file or JPEG with nested settings");
  }

  const gpsAlbum = folder("gps.ARW", "gps.ARW.jpg", "gps.jpg", "gps.jpg.xmp");
  await navigate(gpsAlbum);
  await row("gps.ARW").click();
  const inspector = page.locator(".info-pane");
  await inspector.getByText(/30\.00000° N/).waitFor();
  const gpsFile = path.join(gpsAlbum, "gps.jpg.xmp");
  fs.writeFileSync(gpsFile, fs.readFileSync(gpsFile, "utf8").replace("30N", "55N") + "\n");
  await page.getByRole("button", { name: "Refresh file tree" }).click();
  await inspector.getByText(/55\.00000° N/).waitFor();
  assert.deepEqual(await highlightedFiles(), ["gps.ARW"]);
  console.log("PASS #132 RAW inspector tracks GPS from the secondary JPEG sidecar");

  const protectedDest = folder("shared.jpg", "shared.jpeg", "shared.xmp");
  const protectedXmp = path.join(protectedDest, "shared.xmp");
  fs.writeFileSync(protectedXmp, "<xmp/>");
  await navigate(folder("shared.jpg", "shared.xmp"));
  await cards.first().click();
  await key("Control+c");
  await navigate(protectedDest);
  await key("Control+v");
  const conflict = page.locator(".conflict-dialog");
  await conflict.getByText(/Another photo uses this sidecar/).waitFor();
  assert(await conflict.getByRole("button", { name: "Replace" }).isDisabled());
  await conflict.getByRole("button", { name: "Keep both" }).click();
  await page.getByText("Copied 2 items", { exact: true }).waitFor();
  assert.equal(fs.readFileSync(protectedXmp, "utf8"), "<xmp/>");
  assert(fs.existsSync(path.join(protectedDest, "shared (1).xmp")));
  console.log("PASS protected replacement offers Keep both and preserves shared XMP");

  // Keep the action row on screen even when both destination paths wrap.
  const sourcePair = folder("photo.jpg", "photo.xmp");
  const longDest = path.join(folder(), ...Array(8).fill("summer album " + "W".repeat(90)));
  fs.mkdirSync(longDest, { recursive: true });
  for (const name of fs.readdirSync(sourcePair)) {
    fs.copyFileSync(path.join(sourcePair, name), path.join(longDest, name));
    fs.appendFileSync(path.join(longDest, name), " ");
  }
  const contents = dir => fs.readdirSync(dir).sort().map(name => [name, fs.readFileSync(path.join(dir, name))]);
  const before = [contents(sourcePair), contents(longDest)];
  const main = await app.browserWindow(page);
  const originalSize = await main.evaluate(win => win.getSize());
  await main.evaluate(win => win.setSize(860, 520));
  await page.waitForFunction(() => innerWidth <= 860 && innerHeight <= 520);
  await navigate(sourcePair);
  await cards.first().click();
  await key("Control+c");
  await page.getByText(/ready to copy/).waitFor();
  await navigate(longDest);
  await key("Control+v");
  await conflict.waitFor();
  assert.equal(await conflict.locator("li").count(), 2);
  assert(await conflict.locator("ul").evaluate(list => {
    list.scrollTop = list.scrollHeight;
    return list.scrollTop > 0 && list.scrollWidth <= list.clientWidth &&
      list.lastElementChild.getBoundingClientRect().bottom <= list.getBoundingClientRect().bottom + 1;
  }));
  assert(await conflict.getByRole("button").evaluateAll(buttons => buttons.length === 4 && buttons.every(b => {
    const rect = b.getBoundingClientRect();
    return rect.top >= 0 && rect.left >= 0 && rect.right <= innerWidth && rect.bottom <= innerHeight;
  })));
  await conflict.getByRole("button", { name: "Cancel" }).click();
  await conflict.waitFor({ state: "hidden" });
  assert.deepEqual([contents(sourcePair), contents(longDest)], before);
  await main.evaluate((win, size) => win.setSize(...size), originalSize);
  await main.dispose();
  console.log("PASS #146 long conflict paths scroll independently of visible actions at minimum size");

  const batchSource = folder("a.jpg", "b.jpg"), batchDest = folder("a.jpg", "b.jpg");
  for (const name of fs.readdirSync(batchDest)) fs.appendFileSync(path.join(batchDest, name), " ");
  const batchBefore = [contents(batchSource), contents(batchDest)];
  await navigate(batchSource);
  await key("Control+a");
  await key("Control+c");
  await page.getByText("2 items ready to copy").waitFor();
  await navigate(batchDest);
  await cards.first().click();
  const review = name => page.getByRole("dialog", { name: "File conflict for " + name });
  const cancelFocused = () => conflict.getByRole("button", { name: "Cancel" })
    .evaluate(button => document.activeElement === button);
  await key("Control+v");
  await review("a.jpg").waitFor();
  assert(await cancelFocused());
  for (const direction of ["Tab", "Shift+Tab"]) {
    await key(direction);
    assert(await conflict.evaluate(dialog => dialog.contains(document.activeElement)));
  }
  await key("Delete");
  assert.equal(await page.locator(".delete-dialog").count(), 0);
  await conflict.getByRole("button", { name: "Replace" }).click();
  await review("b.jpg").waitFor();
  assert(await cancelFocused());
  await key("Escape");
  await conflict.waitFor({ state: "hidden" });
  await page.getByText(/Transfer cancelled/).waitFor();
  assert(await cards.first().evaluate(card => document.activeElement === card));
  assert.deepEqual([contents(batchSource), contents(batchDest)], batchBefore);
  await key("Control+v");
  await review("a.jpg").waitFor();
  await conflict.getByRole("button", { name: "Cancel" }).click();
  await conflict.waitFor({ state: "hidden" });
  assert(await cards.first().evaluate(card => document.activeElement === card));
  assert.deepEqual([contents(batchSource), contents(batchDest)], batchBefore);
  console.log("PASS #147 modal conflict keyboard focus, batch cancellation and fresh paste");

  await navigate(folder("alpha.jpg", "alpha.xmp"));
  await cards.first().click();
  await key("Control+c");
  await page.getByText(/ready to copy/).waitFor();
  const previousFolder = folder(), pasteFolder = folder();
  await navigate(previousFolder);
  await address.fill(pasteFolder);
  // A Playwright round trip after blur can hide a stale keyboard handler.
  // Paste as soon as the address bar releases focus.
  await address.evaluate(input => input.addEventListener("blur", () => {
    document.body.dispatchEvent(new KeyboardEvent("keydown", {
      key: "v", code: "KeyV", ctrlKey: true, bubbles: true, cancelable: true,
    }));
  }, { once: true }));
  await address.press("Enter");
  await page.getByText(/Copied 2 items/).waitFor();
  assert.deepEqual(fs.readdirSync(previousFolder), []);
  assert.deepEqual(fs.readdirSync(pasteFolder).sort(), ["alpha.jpg", "alpha.xmp"]);
  console.log("PASS #107 immediate paste after navigation");

  const active = folder(), draft = folder();
  await navigate(active);
  await address.fill(draft);
  await page.locator(".status-bar").click();
  assert.equal(await address.inputValue(), active);
  await key("Control+v");
  await page.getByText(/Copied 2 items/).waitFor();
  assert.deepEqual(fs.readdirSync(active).sort(), ["alpha.jpg", "alpha.xmp"]);
  assert.deepEqual(fs.readdirSync(draft), []);
  await address.fill(path.join(active, "missing"));
  await address.press("Enter");
  await page.locator(".status-bar.error").waitFor();
  assert.equal(await address.inputValue(), path.join(active, "missing"));
  await key("Tab");
  assert.equal(await address.inputValue(), active);
  console.log("PASS #119 leaving Path restores the actual paste destination");

  if (process.platform === "linux") {
    const plain = path.join(root, "Лето");
    const spaced = plain + " ";
    fs.mkdirSync(plain);
    fs.mkdirSync(spaced);
    fs.copyFileSync(new URL("./fixtures/alpha.jpg", import.meta.url), path.join(spaced, "space.jpg"));
    await navigate(spaced, false);
    await page.waitForFunction(() => document.querySelector(".thumb-name")?.textContent === "space.jpg");
    await address.click();
    await key("Enter");
    await page.waitForFunction(() => !document.querySelector(".address-input:focus"));
    assert.equal(await address.inputValue(), spaced);
    await navigate(plain);
    await address.fill("~/Лето ");
    await address.press("Enter");
    await page.waitForFunction(dir => document.querySelector(".address-input").value === dir, spaced);
    assert.equal(await cards.count(), 1);
    console.log("PASS #120 local and home-relative paths retain a trailing space");
  }

  const deep = path.join(root, ...Array(5).fill("WWWWWWWWWWWWWWWWWWWW"), "Last folder");
  fs.mkdirSync(deep, { recursive: true });
  await navigate(deep, false);
  const waitForEnd = () => page.waitForFunction(() => {
    const input = document.querySelector(".address-input");
    return input.scrollWidth > input.clientWidth &&
      input.scrollLeft + input.clientWidth >= input.scrollWidth - 2;
  });
  await waitForEnd();
  assert.equal(await address.getAttribute("title"), deep);
  const window = await app.browserWindow(page);
  const size = await window.evaluate(win => win.getSize());
  const initialWidth = await address.evaluate(input => input.clientWidth);
  await window.evaluate(win => win.setSize(860, 650));
  await page.waitForFunction(width => document.querySelector(".address-input").clientWidth < width, initialWidth);
  await waitForEnd();
  await address.click();
  await key("Home");
  await page.waitForFunction(() => document.querySelector(".address-input").scrollLeft === 0);
  await key("Tab");
  await waitForEnd();
  await window.evaluate((win, size) => win.setSize(...size), size);
  await window.dispose();
  console.log("PASS #122 long addresses show the last folder on blur and resize");

  // Exercise keyboard resizing while arrows would normally change the displayed photo.
  const resizeAlbum = folder("a.jpg", "b.jpg");
  await navigate(resizeAlbum);
  await cards.first().dblclick();
  await viewer.waitFor();
  const dividers = page.getByRole("separator", { name: /^Resize/ });
  const widths = () => dividers.evaluateAll(nodes => nodes.map(node => {
    const pane = document.getElementById(node.getAttribute("aria-controls"));
    const width = pane.getBoundingClientRect().width;
    if (Number(node.ariaValueNow) !== width || width < Number(node.ariaValueMin) ||
        width > Number(node.ariaValueMax)) throw Error("Invalid pane width or limits");
    return width;
  }));
  const [left, right] = await widths();
  for (const [i, expected] of [[0, [left + 10, right]], [1, [left + 10, right - 10]]]) {
    const divider = dividers.nth(i);
    await divider.focus();
    await key("Shift+Tab");
    await key("Tab");
    assert(await divider.evaluate(node => node.matches(":focus-visible")));
    await key("ArrowRight");
    assert.deepEqual(await widths(), expected);
    assert.equal(await page.locator(".viewer-filename").textContent(), "a.jpg");
  }
  await key("ArrowLeft");
  assert.deepEqual(await widths(), [left + 10, right]);
  const resizeWindow = await app.browserWindow(page);
  await resizeWindow.evaluate(win => win.setSize(860, 520));
  const viewportWidth = await resizeWindow.evaluate(win => win.getContentSize()[0]);
  await page.waitForFunction(width => innerWidth === width, viewportWidth);
  const treeDivider = dividers.first();
  const drag = async x => {
    const bounds = await treeDivider.boundingBox();
    await page.mouse.move(bounds.x + 2, bounds.y + 20);
    await page.mouse.down();
    await page.mouse.move(x, bounds.y + 20);
    await page.mouse.up();
  };
  await drag(800);
  assert.deepEqual(await widths(), [viewportWidth - 230 - right, right]);
  await treeDivider.press("ArrowRight");
  assert.equal(await page.locator(".center-pane").evaluate(node => node.clientWidth), 220);
  await drag(50);
  await treeDivider.press("ArrowLeft");
  assert.deepEqual(await widths(), [140, right]);
  await treeDivider.press("ArrowRight");
  await dividers.last().press("ArrowRight");
  const saved = await widths();
  assert.deepEqual(saved, [150, right - 10]);
  await resizeWindow.evaluate((win, size) => win.setSize(...size), size);
  await resizeWindow.dispose();
  // The key release must enqueue the save before an immediate reload.
  const settings = await page.evaluate(() => window.amba.invoke("load_shell_settings"));
  assert.deepEqual(settings.paneSizes, { fileTreeWidth: saved[0], infoPanelWidth: saved[1] });
  await page.reload();
  await page.waitForFunction(() => document.querySelector(".address-input")?.value);
  assert.deepEqual(await widths(), saved);
  console.log("PASS #149 keyboard and pointer pane resizing, width limits, viewer selection and restore");

  const click = name => page.getByRole("button", { name, exact: true }).click();
  const filtered = folder("a.jpg", "a.xmp", "b.jpg");
  await navigate(filtered);
  await cards.first().click();
  await click("Filter");
  await click("4★");
  const count = page.locator(".gallery-count");
  await count.getByText("1 / 2", { exact: true }).waitFor();
  assert.deepEqual(await page.locator(".selected.thumb-card").allTextContents(), ["a.jpg"]);
  await key("Control+h");
  await options.click();
  assert.equal(await hidden.getAttribute("aria-checked"), "true");
  await key("Escape");
  // A watcher refresh changes the index as well. Wait for the new total.
  fs.copyFileSync(path.join(filtered, "b.jpg"), path.join(filtered, "c.jpg"));
  await count.getByText("1 / 3", { exact: true }).waitFor();
  assert.deepEqual(await page.locator(".selected.thumb-card").allTextContents(), ["a.jpg"]);
  await click("None");
  await count.getByText("2 / 3", { exact: true }).waitFor();
  assert.equal(await page.locator(".selected.thumb-card").count(), 0);
  await key("Delete");
  assert.equal(await page.locator(".delete-confirm").count(), 0);
  console.log("PASS #112 rating selection through filtering and refresh");

  const ratingValue = page.locator(".editable-rating span");
  await cards.first().click();
  await ratingValue.filter({ hasText: /^none$/ }).waitFor();
  await click("Edit rating");
  await key("Escape");
  await page.locator(".edit-rating:focus").waitFor();
  assert.equal(await ratingValue.textContent(), "none");
  await click("Edit rating");
  await click("3 stars");
  await count.getByText("1 / 3", { exact: true }).waitFor();
  assert.equal(await page.locator(".selected.thumb-card").count(), 0);
  await click("Clear");
  await click("Content");
  const rated = cards.filter({ hasText: "b.jpg" });
  await rated.getByText("★★★", { exact: true }).waitFor();
  await rated.click();
  await ratingValue.filter({ hasText: /^★★★$/ }).waitFor();
  await click("Edit rating");
  await click("5 stars");
  await rated.getByText("★★★★★", { exact: true }).waitFor();
  await ratingValue.filter({ hasText: /^★★★★★$/ }).waitFor();
  await click("Edit rating");
  await click("Clear rating");
  await rated.getByText("none", { exact: true }).waitFor();
  await ratingValue.filter({ hasText: /^none$/ }).waitFor();
  await click("Tiles");
  console.log("PASS #161 cancel, set, change and clear JPEG ratings in Image Info, Content and filters");
  await page.reload();
  await options.click();
  assert.equal(await hidden.getAttribute("aria-checked"), "true");
  console.log("PASS hidden file preference after reload");

  // Exercise the real sandboxed preload and window ownership before IPC stubbing.
  const viewerUrl = page.url();
  async function checkCsp(target) {
    const blocked = await target.evaluate(() => new Promise(resolve => {
      const probe = document.createElement("script");
      probe.textContent = "document.documentElement.dataset.ambaInline = 'allowed'";
      document.addEventListener("securitypolicyviolation", event => {
        if (event.blockedURI === "inline") resolve(event.effectiveDirective);
      }, { once: true });
      document.head.append(probe);
      probe.remove();
      if (document.documentElement.dataset.ambaInline) resolve("allowed");
      setTimeout(() => resolve("no policy event"), 2000);
    }));
    assert.match(blocked, /^script-src/);
  }
  async function checkNavigation(target) {
    const original = target.url();
    const window = await app.browserWindow(target);
    const prevented = await window.evaluate(win => new Promise(resolve => {
      win.webContents.once("will-frame-navigate", event => resolve(event.defaultPrevented));
      setTimeout(() => resolve("no navigation event"), 3000);
      void win.webContents.executeJavaScript('location.assign("index.html?unexpected=1")');
    }));
    assert.equal(prevented, true);
    assert.equal(target.url(), original);
    await window.dispose();
  }
  await checkCsp(page);
  await app.evaluate(({ shell }) => {
    globalThis.mapLinks = [];
    shell.openExternal = async url => { globalThis.mapLinks.push(url); };
  });
  const links = ["https://www.openstreetmap.org/copyright", "https://www.google.com/maps/search/?api=1&query=55%2C39"];
  for (const link of links) await page.evaluate(url => { window.open(url); }, link);
  assert.deepEqual(await app.evaluate(() => globalThis.mapLinks), links);
  assert.equal(await page.evaluate(() => window.open("https://example.invalid/") === null), true);
  assert.equal(page.url(), viewerUrl);
  assert.equal(app.windows().length, 1);
  assert.equal(await page.evaluate(() => window.amba.invoke("preview_positions", { paths: [] })
    .then(() => false, () => true)), true);
  for (let attempt = 0; attempt < 2; attempt++) {
    offline = attempt === 0;
    const opened = app.waitForEvent("window", { timeout: 10000 });
    await page.evaluate(dir => window.amba.invoke("open_position_editor", {
      paths: [dir + "/a.jpg"], folder: dir, showHidden: true, photo: null,
    }), filtered);
    const editor = await opened;
    await editor.getByText(/Files affected by Save/).waitFor({ timeout: 10000 });
    await checkCsp(editor);
    assert.equal(await editor.evaluate(() => window.amba.invoke("list_storage")
      .then(() => false, () => true)), true);
    assert(await app.evaluate(({ BrowserWindow }) => {
      const windows = BrowserWindow.getAllWindows();
      const child = windows.find(w => w.getParentWindow());
      return child && windows.length === 2 && !child.getParentWindow().isDestroyed() &&
        windows.every(w => w.webContents.getLastWebPreferences().sandbox);
    }));
    if (offline) {
      const retry = editor.getByRole("button", { name: "Map unavailable · Retry" });
      await retry.waitFor({ timeout: 5000 });
      offline = false;
      await retry.click();
      await editor.waitForFunction(() => {
        const tiles = Array.from(document.querySelectorAll(".osm-map-tile"));
        return tiles.length && tiles.every(t => t.naturalWidth && !t.src.includes("?retry="));
      }, null, { timeout: 6000 });
      console.log("PASS #141 manual offline tile retry preserves cache URLs");
    }
    const closed = editor.waitForEvent("close", { timeout: 10000 });
    const cancel = await editor.getByRole("button", { name: "Cancel" }).elementHandle();
    if (attempt === 1) await checkNavigation(editor);
    // The click destroys the renderer. Let Playwright finish its evaluation
    // first and use the actual close event as the acknowledgement.
    await cancel.evaluate(button => { setTimeout(() => button.click(), 0); });
    await closed;
  }
  console.log("PASS #140 restricted windows and #143 repeated position editor open and close");

  // Drive a partial move through the keyboard with injected physical outcomes.
  const source = folder("partial.jpg", "partial.xmp");
  const destination = folder();
  await navigate(source);
  await cards.first().click();
  await key("Control+x");
  await navigate(destination);
  const reportWindow = await app.browserWindow(page);
  await reportWindow.evaluate(win => win.setSize(860, 650));
  await app.evaluate(({ ipcMain }, { source, destination }) => {
    const row = (name, status, step, error = null, recoveryPaths = []) => ({
      path: source + "/" + name, destination: destination + "/" + name, status, step,
      error, code: error ? "busy" : null, recoveryPaths, affectedFolders: [],
    });
    ipcMain.removeHandler("amba:invoke");
    ipcMain.handle("amba:invoke", (_, cmd, args) => {
      if (cmd === "plan_transfer") return [{ source: args.sources[0], members: [{ path: args.sources[0] }], conflict: false }];
      if (cmd === "check_clipboard_cut") return true;
      if (cmd === "move_paths") return { outcomes: [
        row("partial.jpg", "completed", "move"),
        row("shared.xmp", "completed", "copy"),
        row("partial.xmp", "failed", "move", "File locked"),
        row("previous.jpg", "failed", "rollback", "Restore failed", [destination + "/recovery/previous.jpg"]),
      ] };
      if (cmd === "open_folder") return { path: args.path, entries: [], shots: [], jpegCount: 0, shotCount: 0, itemCount: 0 };
      if (cmd === "list_dir") return [];
      return null;
    });
  }, { source, destination });
  await key("Control+v");
  const report = page.getByRole("dialog", { name: "File operation results" });
  await report.waitFor();
  assert.equal(await report.locator("li").count(), 4);
  assert.match(await report.innerText(), /Copied .*shared\.xmp/);
  assert.match(await report.innerText(), /Moved .*partial\.jpg/);
  await report.getByText("Hide", { exact: true }).click();
  await navigate(source, false);
  await page.getByRole("button", { name: "View results (1)" }).click();
  assert.match(await report.innerText(), /File locked/);
  assert.match(await report.innerText(), /recovery\/previous.jpg/);
  await report.getByText("Copy results").click();
  await report.getByText("Copied", { exact: true }).waitFor();
  assert.match(await app.evaluate(({ clipboard }) => clipboard.readText()), /recovery\/previous.jpg/);
  await report.getByText("Dismiss all results").click();
  assert.equal(await page.locator(".status-results").count(), 0);
  await reportWindow.evaluate((win, size) => win.setSize(...size), size);
  await reportWindow.dispose();
  console.log("PASS #136 partial move outcomes survive navigation at minimum width");

  // Run last. Hold the saved remote folder and discovery replies independently
  // while exercising the production preload and renderer in this test window.
  await app.evaluate(({ ipcMain }) => {
    const pending = new Map(["list_network", "list_storage", "list_roots", "resolve_startup_folder"]
      .map(cmd => [cmd, Promise.withResolvers()]));
    globalThis.releaseStartup = (cmd, value) => pending.get(cmd).resolve(value);
    ipcMain.removeHandler("amba:invoke");
    ipcMain.handle("amba:invoke", (_, cmd, args) => {
      switch (cmd) {
        case "load_shell_settings":
          return { lastFolder: "smb://nas/photos", paneSizes: { fileTreeWidth: 240, infoPanelWidth: 300 } };
        case "app_info": return { name: "Amba", version: "test" };
        case "list_network":
          if (!args.mappedOnly) return ["smb://nas"];
          break;
        case "open_folder":
          if (args.path === globalThis.delayedOpen?.path) return globalThis.delayedOpen.promise;
          return { path: args.path, entries: [], shots: [], jpegCount: 0, shotCount: 0, itemCount: 0 };
      }
      return pending.get(cmd)?.promise ?? null;
    });
  });
  await page.reload();
  const home = page.getByRole("button", { name: "Home", exact: true });
  await home.waitFor();
  const { home: homePath, root: drive } = await page.evaluate(() => ({
    home: window.amba.home, root: window.amba.root,
  }));
  assert(await page.getByRole("button", { name: drive === "/" ? "File System" : drive, exact: true }).isVisible());
  await home.click();
  await page.locator(".current-folder").getByText("Home", { exact: true }).waitFor();
  assert.equal(await address.inputValue(), homePath);
  assert.equal(await network.getAttribute("aria-expanded"), "false");
  await network.click();
  await page.getByText("Searching for computers…").waitFor();
  await app.evaluate((_, { drive, homePath }) => {
    globalThis.releaseStartup("resolve_startup_folder", { currentFolder: "smb://nas/photos", homeFolder: homePath });
    globalThis.releaseStartup("list_roots", [drive]);
    globalThis.releaseStartup("list_network", []);
  }, { drive, homePath });
  await page.getByRole("button", { name: "nas", exact: true }).waitFor();
  await app.evaluate(() => globalThis.releaseStartup("list_storage", [
    { name: "OneDrive", path: "/run/user/5/gvfs/onedrive:host=example.com,user=user" },
  ]));
  await page.getByRole("button", { name: "OneDrive", exact: true }).waitFor();
  assert.equal(await address.inputValue(), homePath);
  console.log("PASS local navigation before discovery and late network restore");

  // Complete the previous request while the next address is being edited.
  for (const fail of [false, true]) {
    const slow = "smb://nas/photos/" + (fail ? "missing" : "slow");
    await app.evaluate((_, path) => {
      globalThis.delayedOpen = { path, ...Promise.withResolvers() };
    }, slow);
    await address.fill(slow);
    await address.press("Enter");
    await page.getByText(/opening folder/).waitFor();
    await address.fill(draft);
    await key("ArrowLeft");
    await app.evaluate((_, fail) => {
      const { path, resolve, reject } = globalThis.delayedOpen;
      delete globalThis.delayedOpen;
      if (fail) reject(new Error("Folder unavailable"));
      else resolve({ path, entries: [], shots: [], jpegCount: 0, shotCount: 0, itemCount: 0 });
    }, fail);
    await page.getByText(/opening folder/).waitFor({ state: "hidden" });
    assert.equal(await address.inputValue(), draft);
    assert(await address.evaluate(input => document.activeElement === input &&
      input.selectionStart === input.value.length - 1));
    await key("Escape");
    assert.equal(await address.inputValue(), "smb://nas/photos/slow");
  }
  console.log("PASS #121 delayed success and failure preserve newer Path edits and caret");
  await checkNavigation(page);
  console.log("PASS #140 CSP and document navigation restrictions in viewer and editor");
} catch (error) {
  if (page && !page.isClosed()) {
    console.error("Window and Path dimensions", await page.evaluate(() => {
      const field = document.querySelector(".address-input");
      return { width: innerWidth, height: innerHeight, field: field?.clientWidth,
        content: field?.scrollWidth, offset: field?.scrollLeft };
    }).catch(() => "unavailable"));
    if (process.env.AMBA_TEST_REPORT_DIR) {
      await page.screenshot({ path: path.join(process.env.AMBA_TEST_REPORT_DIR, "gui-failure.png"),
        timeout: 5000 }).catch(e => console.warn(e.message));
    }
  }
  throw error;
} finally {
  await app.close();
  fs.rmSync(root, { recursive: true });
}
