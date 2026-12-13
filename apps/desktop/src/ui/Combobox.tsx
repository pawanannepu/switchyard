// A text field with a filterable list under it (the ARIA editable combobox
// with a listbox popup). The value is always the text in the field, so a value
// that isn't in the list is fine; the list only helps you find one.

import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { strings } from "../strings.ts";
import { Icon } from "./icons.tsx";

const t = strings.ui.combobox;
/** Space between the field and its list, and between the list and the window's edge, in px. */
const GAP = 4;
const EDGE = 8;
const MAX_HEIGHT = 320;
const MIN_WIDTH = 320;

export interface ComboboxOption {
  value: string;
  /** Shown instead of the value, with the value beside it. */
  label?: string | null | undefined;
  description?: string | null | undefined;
}

export interface ComboboxProps {
  label: string;
  hideLabel?: boolean;
  value: string;
  onChange: (value: string) => void;
  options: readonly ComboboxOption[];
  /** What leaving the field empty means: the first choice, and the placeholder. */
  empty: { label: string; description?: string };
  /** Whether typed text can be a value; when not, the list doesn't offer it. Anything can by default. */
  accepts?: ((text: string) => boolean) | undefined;
  /** Shown under the field, and announced when it changes. */
  hint?: ReactNode;
  disabled?: boolean;
}

interface Item extends ComboboxOption {
  key: string;
  /** The typed text itself, offered when no option is exactly that. */
  typed?: boolean;
}

/** Whether every word of `query` is in the option's label or value. */
function matches(query: string, option: ComboboxOption): boolean {
  const text = `${option.label ?? ""} ${option.value}`.toLowerCase();
  return query
    .toLowerCase()
    .split(/\s+/)
    .every((word) => text.includes(word));
}

type ItemSource = Pick<ComboboxProps, "options" | "empty" | "accepts" | "value">;

function itemsFor({ options, empty, accepts, value }: ItemSource, filter: boolean): Item[] {
  const text = value.trim();
  const filtering = filter && text !== "";
  const items: Item[] = filtering ? [] : [{ key: "empty", value: "", ...empty }];
  for (const o of options) if (!filtering || matches(text, o)) items.push({ ...o, key: `o:${o.value}` });
  if (text && (accepts?.(text) ?? true) && !options.some((o) => o.value === text)) {
    items.push({ key: "typed", value: text, typed: true });
  }
  return items;
}

interface Placement {
  left: number;
  width: number;
  maxHeight: number;
  top?: number;
  bottom?: number;
}

/** Under the field, or above it when there's more room there. */
function place(field: DOMRect): Placement {
  const width = Math.min(Math.max(field.width, MIN_WIDTH), window.innerWidth - 2 * EDGE);
  const left = Math.max(EDGE, Math.min(field.left, window.innerWidth - width - EDGE));
  const below = window.innerHeight - field.bottom - GAP - EDGE;
  const above = field.top - GAP - EDGE;
  return below >= MAX_HEIGHT || below >= above
    ? { left, width, top: field.bottom + GAP, maxHeight: Math.min(MAX_HEIGHT, below) }
    : { left, width, bottom: window.innerHeight - field.top + GAP, maxHeight: Math.min(MAX_HEIGHT, above) };
}

export function Combobox({
  label,
  hideLabel = false,
  value,
  onChange,
  options,
  empty,
  accepts,
  hint,
  disabled = false,
}: ComboboxProps) {
  const id = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const activeRef = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  // Only typing filters, so opening the list always shows every option.
  const [filter, setFilter] = useState(false);
  const [activeKey, setActiveKey] = useState<string | null>(null);
  const [placement, setPlacement] = useState<Placement | null>(null);

  const items = useMemo(
    () => itemsFor({ options, empty, accepts, value }, filter),
    [options, empty, accepts, value, filter],
  );
  const found = items.findIndex((i) => i.key === activeKey);
  const active = found >= 0 ? found : 0;
  const activeItem = items[active];

  const show = () => {
    if (disabled || open) return;
    setFilter(false);
    setActiveKey(
      itemsFor({ options, empty, accepts, value }, false).find((i) => i.value === value.trim())?.key ?? null,
    );
    setOpen(true);
  };
  const choose = (item: Item) => {
    onChange(item.value);
    setOpen(false);
  };

  useLayoutEffect(() => {
    if (!open) return;
    const measure = () => {
      if (inputRef.current) setPlacement(place(inputRef.current.getBoundingClientRect()));
    };
    measure();
    window.addEventListener("resize", measure);
    // Captured, so it also hears the dialog's own scrolling.
    window.addEventListener("scroll", measure, true);
    return () => {
      window.removeEventListener("resize", measure);
      window.removeEventListener("scroll", measure, true);
    };
  }, [open]);

  const shownKey = open && placement ? activeItem?.key : undefined;
  useEffect(() => {
    if (shownKey !== undefined) activeRef.current?.scrollIntoView({ block: "nearest" });
  }, [shownKey]);

  const move = (to: number) => {
    setActiveKey(items[(to + items.length) % items.length]?.key ?? null);
  };

  return (
    <div className="sy-field">
      <label htmlFor={id} className={hideLabel ? "sy-visually-hidden" : "sy-field-label"}>
        {label}
      </label>
      <div className="sy-combobox">
        <input
          ref={inputRef}
          id={id}
          className="sy-input"
          role="combobox"
          aria-expanded={open}
          aria-controls={`${id}-list`}
          aria-autocomplete="list"
          aria-activedescendant={open && activeItem ? `${id}-${activeItem.key}` : undefined}
          aria-describedby={hint ? `${id}-hint` : undefined}
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="off"
          spellCheck={false}
          placeholder={empty.label}
          title={value}
          disabled={disabled}
          value={value}
          onClick={show}
          onBlur={() => {
            setOpen(false);
          }}
          onChange={(e) => {
            onChange(e.target.value);
            setFilter(true);
            setActiveKey(null);
            setOpen(true);
          }}
          onKeyDown={(e) => {
            if (e.metaKey || e.ctrlKey || e.altKey || e.nativeEvent.isComposing) return;
            if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault();
              if (!open) show();
              else move(active + (e.key === "ArrowDown" ? 1 : -1));
            } else if (open && e.key === "Enter" && activeItem) {
              e.preventDefault();
              choose(activeItem);
            } else if (open && e.key === "Escape") {
              // Only the list closes, not the dialog it is in.
              e.preventDefault();
              e.stopPropagation();
              setOpen(false);
            }
          }}
        />
        <Icon.ChevronDown className="sy-combobox-arrow" />
      </div>
      {open && placement && items.length > 0 && (
        <div
          id={`${id}-list`}
          role="listbox"
          tabIndex={-1}
          aria-label={label}
          className="sy-listbox sy-combobox-list"
          style={placement}
          // Keeps focus in the field, also when its scrollbar is dragged.
          onMouseDown={(e) => {
            e.preventDefault();
          }}
        >
          {items.map((item) => (
            // The field handles the keys; options are never focused.
            // eslint-disable-next-line jsx-a11y/click-events-have-key-events
            <div
              key={item.key}
              id={`${id}-${item.key}`}
              ref={item === activeItem ? activeRef : null}
              role="option"
              tabIndex={-1}
              aria-selected={!filter && item.value === value.trim()}
              data-active={item === activeItem}
              className="sy-option sy-combobox-option"
              onClick={() => {
                choose(item);
              }}
            >
              <span>{item.typed ? t.useTyped(item.value) : (item.label ?? item.value)}</span>
              {item.label && item.value && <span className="sy-mono sy-faint">{item.value}</span>}
              {item.description && <span className="sy-field-hint">{item.description}</span>}
            </div>
          ))}
        </div>
      )}
      <div id={`${id}-hint`} className="sy-field-hint" role="status">
        {hint}
      </div>
    </div>
  );
}
