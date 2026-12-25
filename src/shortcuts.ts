type FileShortcut = "copy" | "cut" | "paste" | "delete";

export function fileShortcut(
  event: Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "metaKey" | "altKey">,
  macDelete = false,
): FileShortcut | null {
  if (event.altKey) return null;
  if (
    event.key === "Delete" ||
    event.key === "Del" ||
    event.code === "Delete" ||
    (macDelete && event.key === "Backspace")
  ) {
    return "delete";
  }
  if (!event.ctrlKey && !event.metaKey) return null;

  // Use the physical key for non-Latin layouts, but respect remapped Latin letters.
  const key = /^[a-z]$/i.test(event.key) ? event.key.toLowerCase() : event.code;
  switch (key) {
    case "c":
    case "KeyC":
      return "copy";
    case "x":
    case "KeyX":
      return "cut";
    case "v":
    case "KeyV":
      return "paste";
    default:
      return null;
  }
}
