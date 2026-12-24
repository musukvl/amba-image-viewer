type AddressBarProps = {
  value: string;
  showHidden: boolean;
  onChange: (value: string) => void;
  onSubmit: (value: string) => void;
  onReset: () => void;
  onShowHiddenChange: (value: boolean) => void;
};

export function AddressBar({
  value,
  showHidden,
  onChange,
  onSubmit,
  onReset,
  onShowHiddenChange,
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
        onKeyDown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            onSubmit(value.trim());
          }
          if (event.key === "Escape") {
            onReset();
          }
        }}
      />
      <label className="show-hidden">
        <input
          type="checkbox"
          checked={showHidden}
          onChange={(event) => {
            onShowHiddenChange(event.target.checked);
            event.currentTarget.blur();
          }}
        />
        Show hidden
      </label>
    </header>
  );
}
