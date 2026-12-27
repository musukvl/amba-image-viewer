import { useRef, useState } from "react";

type AddressBarProps = {
  value: string;
  onSubmit: (value: string) => Promise<boolean>;
};

export function AddressBar({ value, onSubmit }: AddressBarProps) {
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
        className="address-input"
        value={draft ?? value}
        spellCheck={false}
        aria-label="Current folder path"
        onChange={(event) => edit(event.target.value)}
        onBlur={() => edit(null)}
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
