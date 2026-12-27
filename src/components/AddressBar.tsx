type AddressBarProps = {
  value: string;
  onChange: (value: string) => void;
  onSubmit: (value: string) => Promise<boolean>;
  onReset: () => void;
};

export function AddressBar({
  value,
  onChange,
  onSubmit,
  onReset,
}: AddressBarProps) {
  return (
    <header className="address-bar" aria-label="Address bar">
      <img className="app-logo" src="./logo.png" alt="Amba" width={22} height={22} />
      <span className="address-label">Path</span>
      <input
        className="address-input"
        value={value}
        spellCheck={false}
        aria-label="Current folder path"
        onChange={(event) => onChange(event.target.value)}
        onBlur={onReset}
        onKeyDown={async (event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            const input = event.currentTarget;
            if (await onSubmit(value.trim())) input.blur();
          }
          if (event.key === "Escape") {
            onReset();
          }
        }}
      />
    </header>
  );
}
