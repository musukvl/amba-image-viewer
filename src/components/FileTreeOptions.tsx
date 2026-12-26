import { useId, useRef } from "react";

type Props = {
  ready: boolean;
  showHidden: boolean;
  onShowHiddenChange: (value: boolean) => void;
  onCollapseAll: () => void;
};

export function FileTreeOptions({ ready, showHidden, onShowHiddenChange, onCollapseAll }: Props) {
  const id = useId();
  const menu = useRef<HTMLDivElement>(null);
  const shortcut = navigator.platform.startsWith("Mac") ? "⌘H" : "Ctrl+H";

  function close() {
    menu.current?.hidePopover();
  }

  return (
    <>
      <button
        type="button"
        className="tree-options-trigger"
        title="File tree options"
        aria-label="File tree options"
        aria-haspopup="menu"
        popoverTarget={id}
        disabled={!ready}
      >
        <svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
          {[3, 8, 13].map(x => <circle key={x} cx={x} cy="8" r="1.25" />)}
        </svg>
      </button>
      <div
        ref={menu}
        id={id}
        popover="auto"
        role="menu"
        aria-label="File tree options"
        className="tree-options-menu"
        onToggle={event => {
          if (event.newState === "open") event.currentTarget.querySelector("button")?.focus();
        }}
        onKeyDown={event => {
          if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "h") {
            close();
            return;
          }
          event.stopPropagation();
          if (event.key === "Escape" || event.key === "Tab") {
            close();
          } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            event.currentTarget.querySelector<HTMLButtonElement>("button:not(:focus)")?.focus();
          }
        }}
      >
        <button
          type="button"
          role="menuitemcheckbox"
          aria-checked={showHidden}
          onClick={() => {
            close();
            onShowHiddenChange(!showHidden);
          }}
        >
          <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
            {showHidden && <path d="M3 8l3 3 7-7" fill="none" stroke="currentColor" strokeWidth="1.6" />}
          </svg>
          Show hidden
          <kbd aria-hidden="true">{shortcut}</kbd>
        </button>
        <div role="separator" />
        <button type="button" role="menuitem" onClick={() => {
          close();
          onCollapseAll();
        }}>
          <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" aria-hidden="true">
            <path d="M4.5 2.5h9v9M2.5 4.5h9v9h-9zM4.5 9h5" />
          </svg>
          Collapse all
        </button>
      </div>
    </>
  );
}
