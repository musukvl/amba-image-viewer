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
const files = ["one & two.jpg", "a\n--help.xmp"].map(name => path.join(folder, name));
const backend = { invoke: vi.fn() };

beforeEach(() => {
  vi.clearAllMocks();
  backend.invoke.mockResolvedValue(files);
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
  await openAiChat(backend, { app: "codex", paths, folder: false });
  expect(backend.invoke).toHaveBeenCalledWith("ai_paths", { paths, folder: false });
  const url = new URL(vi.mocked(shell.openExternal).mock.calls[0][0]);
  expect(url.protocol + "//" + url.host + url.pathname).toBe("codex://threads/new");
  expect(url.searchParams.size).toBe(2);
  expect(url.searchParams.get("path")).toBe(folder);
  expect(url.searchParams.get("prompt")?.trim().split("\n").slice(1).map(s => JSON.parse(s))).toEqual(files);
});

it.each([
  { selected: [] }, { selected: files.slice(0, 1) }, { selected: files },
])("opens VS Code Chat with the working directory and no prompt (%#)", async ({ selected }) => {
  const paths = selected.length ? selected : [folder];
  backend.invoke.mockResolvedValue(paths);
  const child = Object.assign(new EventEmitter(), { unref: vi.fn() });
  spawn.mockImplementationOnce(() => {
    queueMicrotask(() => { child.emit("spawn"); child.emit("exit", 0); });
    return child;
  });
  await openAiChat(backend, { app: "vscode", folder: !selected.length, paths });
  const [, argv, options] = spawn.mock.calls[0];
  expect(options?.cwd).toBe(folder);
  expect(options?.shell).toBeFalsy();
  expect(argv).toEqual(["chat", ...selected.flatMap(file => ["--add-file", file])]);
});

it("reports missing applications and rejects arbitrary renderer targets", async () => {
  vi.mocked(app.getApplicationNameForProtocol).mockReturnValueOnce("");
  spawn.mockImplementationOnce(() => { throw new Error("ENOENT"); });
  const request = { paths: files, folder: false };
  await expect(openAiChat(backend, { ...request, app: "codex" })).rejects.toThrow("Install");
  await expect(openAiChat(backend, { ...request, app: "vscode" })).rejects.toThrow("VS Code Chat");
  await expect(openAiChat(backend, { ...request, app: "https://example.org" })).rejects.toThrow("Invalid");
  expect(shell.openExternal).not.toHaveBeenCalled();
  expect(spawn).toHaveBeenCalledTimes(1);
});

it("does not launch a chat with a partial selection", async () => {
  backend.invoke.mockResolvedValue(files.slice(0, 1));
  await expect(openAiChat(backend, { app: "codex", paths: files, folder: false })).rejects.toThrow();
  expect(shell.openExternal).not.toHaveBeenCalled();
  expect(spawn).not.toHaveBeenCalled();
});
