import { describe, expect, it } from "vitest";
import { fileShortcut } from "./shortcuts";

const plain = { ctrlKey: false, metaKey: false, altKey: false };
const ctrl = { ...plain, ctrlKey: true };

describe("file shortcuts", () => {
  it.each([
    ["c", "KeyC", "copy"],
    ["C", "KeyC", "copy"],
    ["с", "KeyC", "copy"],
    ["м", "KeyV", "paste"],
    ["ч", "KeyX", "cut"],
    ["v", "", "paste"],
  ])("recognizes Ctrl+%s (%s)", (key, code, action) => {
    expect(fileShortcut({ ...ctrl, key, code })).toBe(action);
    expect(fileShortcut({ ...plain, metaKey: true, key, code })).toBe(action);
    expect(fileShortcut({ ...plain, key, code })).toBeNull();
    expect(fileShortcut({ ...ctrl, altKey: true, key, code })).toBeNull();
  });

  it("respects remapped Latin keys", () => {
    expect(fileShortcut({ ...ctrl, key: "v", code: "KeyC" })).toBe("paste");
    expect(fileShortcut({ ...ctrl, key: "j", code: "KeyC" })).toBeNull();
  });

  it("accepts Delete and preserves Backspace navigation outside Mac selections", () => {
    const backspace = { ...plain, key: "Backspace", code: "Backspace" };
    expect(fileShortcut({ ...plain, key: "Delete", code: "NumpadDecimal" })).toBe("delete");
    expect(fileShortcut({ ...plain, key: "Unidentified", code: "Delete" })).toBe("delete");
    expect(fileShortcut(backspace)).toBeNull();
    expect(fileShortcut(backspace, true)).toBe("delete");
  });
});
