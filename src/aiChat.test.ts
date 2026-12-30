import { EventEmitter } from "node:events";
import path from "node:path";
import { beforeEach, expect, it, vi } from "vitest";
import { app, shell } from "electron";
import { availableAiApps, openAiChat } from "../electron/ai-chat";

vi.mock("electron", () => ({
  app: {
    getApplicationNameForProtocol: vi.fn(() => "Codex"),
    getApplicationInfoForProtocol: vi.fn(async () => ({ path: "/apps/Code.exe" })),
  },
  shell: { openExternal: vi.fn() },
}));
const spawn = vi.hoisted(() => vi.fn());
vi.mock("node:child_process", () => ({ spawn }));
const access = vi.hoisted(() => vi.fn());
vi.mock("node:fs/promises", () => ({
  access, constants: { X_OK: 1 }, stat: async () => ({ isFile: () => true }),
}));

const folder = path.resolve("Мои фото + 100% & #1");
const workspace = path.join(folder, "Album & #2");
const files = ["one & two.jpg", "a\n--help.xmp"].map(name => path.join(folder, name));
const backend = { invoke: vi.fn() };

beforeEach(() => {
  vi.clearAllMocks();
  backend.invoke.mockImplementation(async (_cmd, { paths }) => paths);
});

it("offers only detected chat applications without launching either", async () => {
  access.mockRejectedValue(new Error("not installed"));
  expect(await availableAiApps()).toEqual({ codex: true, vscode: false });
  access.mockResolvedValue(undefined);
  vi.mocked(app.getApplicationNameForProtocol).mockReturnValueOnce("");
  expect(await availableAiApps()).toEqual({ codex: false, vscode: true });
  expect(spawn).not.toHaveBeenCalled();
  expect(shell.openExternal).not.toHaveBeenCalled();
});

it("prepares a Codex draft from resolved paths without interpreting filenames as URL parameters", async () => {
  const paths = ["smb://nas/share/one", "smb://nas/share/two"];
  backend.invoke.mockResolvedValueOnce(files);
  await openAiChat(backend, { app: "codex", files: paths, folder: null });
  expect(backend.invoke).toHaveBeenCalledWith("ai_paths", { paths, folder: false });
  const url = new URL(vi.mocked(shell.openExternal).mock.calls[0][0]);
  expect(url.protocol + "//" + url.host + url.pathname).toBe("codex://threads/new");
  expect(url.searchParams.size).toBe(2);
  expect(url.searchParams.get("path")).toBe(folder);
  expect(url.searchParams.get("prompt")?.trim().split("\n").slice(1).map(s => JSON.parse(s))).toEqual(files);
});

it("uses the selected Codex workspace and keeps both files outside it in the draft", async () => {
  const share = "smb://nas/share/album";
  backend.invoke.mockImplementation(async (_cmd, { paths, folder }) => folder ? [workspace] : paths);
  await openAiChat(backend, { app: "codex", folder: share, files });
  expect(backend.invoke).toHaveBeenCalledWith("ai_paths", { paths: [share], folder: true });
  expect(backend.invoke).toHaveBeenCalledWith("ai_paths", { paths: files, folder: false });
  const url = new URL(vi.mocked(shell.openExternal).mock.calls[0][0]);
  expect(url.searchParams.get("path")).toBe(workspace);
  expect(url.searchParams.get("prompt")?.trim().split("\n").slice(1).map(s => JSON.parse(s))).toEqual(files);
});

it.each([
  { selected: [], directory: workspace },
  { selected: files.slice(0, 1), directory: null },
  { selected: files, directory: null },
  { selected: files, directory: workspace },
])("opens VS Code Chat with the working directory and no prompt (%#)", async ({ selected, directory }) => {
  const child = Object.assign(new EventEmitter(), { unref: vi.fn() });
  spawn.mockImplementationOnce(() => {
    queueMicrotask(() => { child.emit("spawn"); child.emit("exit", 0); });
    return child;
  });
  await openAiChat(backend, { app: "vscode", folder: directory, files: selected });
  const [, argv, options] = spawn.mock.calls[0];
  expect(options?.cwd).toBe(directory ?? folder);
  expect(options?.shell).toBeFalsy();
  expect(argv).toEqual(["chat", ...selected.flatMap(file => ["--add-file", file])]);
});

it("reports missing applications and rejects arbitrary renderer targets", async () => {
  vi.mocked(app.getApplicationNameForProtocol).mockReturnValueOnce("");
  spawn.mockImplementationOnce(() => { throw new Error("ENOENT"); });
  const request = { files, folder: null };
  await expect(openAiChat(backend, { ...request, app: "codex" })).rejects.toThrow("Install");
  await expect(openAiChat(backend, { ...request, app: "vscode" })).rejects.toThrow("VS Code Chat");
  await expect(openAiChat(backend, { ...request, app: "https://example.org" })).rejects.toThrow("Invalid");
  expect(shell.openExternal).not.toHaveBeenCalled();
  expect(spawn).toHaveBeenCalledTimes(1);
});

it("does not launch a chat with a partial selection", async () => {
  backend.invoke.mockResolvedValue(files.slice(0, 1));
  await expect(openAiChat(backend, { app: "codex", files, folder: workspace })).rejects.toThrow();
  backend.invoke.mockImplementation(async (_cmd, { folder, paths }) => folder ? [] : paths);
  await expect(openAiChat(backend, { app: "vscode", files, folder: workspace })).rejects.toThrow();
  expect(shell.openExternal).not.toHaveBeenCalled();
  expect(spawn).not.toHaveBeenCalled();
});
