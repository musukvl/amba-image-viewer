import { useLayoutEffect, useRef, useState } from "react";

type AddressBarProps = {
  value: string;
  onSubmit: (value: string) => Promise<boolean>;
};

function showFolderName(input: HTMLInputElement) {
  if (document.activeElement !== input) input.scrollLeft = input.scrollWidth;
}

export function AddressBar({ value, onSubmit }: AddressBarProps) {
  const field = useRef<HTMLInputElement>(null);
  useLayoutEffect(() => {
    const input = field.current!;
    showFolderName(input);
    const resize = new ResizeObserver(() => showFolderName(input));
    resize.observe(input);
    return () => resize.disconnect();
  }, [value]);

  // The folder may change while a newer address is still being typed.
  const [draft, setDraft] = useState<string | null>(null);
  const editVersion = useRef(0);
  function edit(text: string | null) {
    editVersion.current++;
    setDraft(text);
  }

  return (
    <header className="address-bar" aria-label="Address bar">
      <img className="app-logo" src="./logo.png" alt="Amba" width={22} height={22} />
      <span className="address-label">Path</span>
      <input
        ref={field}
        className="address-input"
        value={draft ?? value}
        title={draft ?? value}
        spellCheck={false}
        aria-label="Current folder path"
        onChange={(event) => edit(event.target.value)}
        onBlur={(event) => {
          edit(null);
          // Chromium resets horizontal scrolling as the input loses focus.
          const input = event.currentTarget;
          requestAnimationFrame(() => showFolderName(input));
        }}
        onKeyDown={async (event) => {
          if (event.nativeEvent.isComposing) return;
          if (event.key === "Enter") {
            event.preventDefault();
            const input = event.currentTarget;
            const submitted = editVersion.current;
            if (await onSubmit(input.value) && submitted === editVersion.current) input.blur();
          }
          if (event.key === "Escape") {
            edit(null);
          }
        }}
      />
    </header>
  );
}
