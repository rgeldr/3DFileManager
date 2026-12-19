import { useId, useRef, useState } from "react";
import { PRINT_FILTERS, printFilterActive, printFilterLabel } from "../lib/printStatus";
import { FilterPopover } from "./FilterPopover";

export function PrintStatusFilter({
  value,
  onChange,
}: {
  value: string;
  onChange: (filter: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const anchorRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const listId = useId();
  const active = printFilterActive(value);

  return (
    <div className="tag-filter-anchor" ref={anchorRef}>
      <button
        type="button"
        className={active ? "tag-filter-button is-active" : "tag-filter-button"}
        aria-expanded={open}
        aria-haspopup="dialog"
        aria-controls={listId}
        aria-label={active ? `Print: ${printFilterLabel(value)}` : "Print"}
        onClick={() => setOpen((current) => !current)}
      >
        {active ? printFilterLabel(value) : "Print"}
      </button>
      {open ? (
        <FilterPopover
          anchorRef={anchorRef}
          label="Filter by print status"
          layoutKey={value}
          onClose={() => setOpen(false)}
          onKeyDown={(event) => {
            if (event.key === "Escape") setOpen(false);
          }}
          focusRef={listRef}
        >
          <div className="tag-filter-list" id={listId} ref={listRef} role="listbox" tabIndex={-1}>
            {PRINT_FILTERS.map((filter) => (
              <button
                key={filter}
                type="button"
                role="option"
                aria-selected={value === filter}
                className={value === filter ? "tag-filter-row is-highlight" : "tag-filter-row"}
                onClick={() => {
                  onChange(filter);
                  setOpen(false);
                }}
              >
                {printFilterLabel(filter)}
              </button>
            ))}
          </div>
        </FilterPopover>
      ) : null}
    </div>
  );
}
