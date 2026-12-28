import React, { useEffect, useId, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChevronDown } from "lucide-react";
import { useKeepFocus } from "@/hooks/useKeepFocus";
import { isComposingKeyEvent } from "@/lib/utils/keyboard";
import { moveOptionFocus } from "@/lib/utils/listbox";
import type { DropdownOption } from "./Dropdown";
import { useSettingLabelId } from "./settingLabel";

interface SearchDropdownProps {
  options: DropdownOption[];
  selectedValue: string;
  selectedLabel: string;
  onSelect: (value: string) => void;
  searchPlaceholder: string;
  noResults: string;
  disabled?: boolean;
  /** Name of the control, outside of a setting that already has a title. */
  label?: string;
  icon?: React.ReactNode;
  buttonClassName: string;
  menuClassName?: string;
}

/** A dropdown with a search field, for long lists. */
export const SearchDropdown: React.FC<SearchDropdownProps> = ({
  options,
  selectedValue,
  selectedLabel,
  onSelect,
  searchPlaceholder,
  noResults,
  disabled = false,
  label,
  icon,
  buttonClassName,
  menuClassName = "inset-x-0",
}) => {
  const { i18n } = useTranslation();
  const settingLabelId = useSettingLabelId();
  const [isOpen, setIsOpen] = useState(false);
  const [query, setQuery] = useState("");
  const containerRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  useKeepFocus(triggerRef, disabled);
  const valueId = useId();
  const listId = useId();

  const matches = useMemo(() => {
    const text = query.trim().toLocaleLowerCase(i18n.language);
    return options.filter((option) =>
      option.label.toLocaleLowerCase(i18n.language).includes(text),
    );
  }, [options, query, i18n.language]);

  useEffect(() => {
    if (!isOpen) return;
    setQuery("");
    searchRef.current?.focus();
    const handleClickOutside = (event: MouseEvent) => {
      if (!containerRef.current?.contains(event.target as Node)) {
        setIsOpen(false);
      }
    };
    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, [isOpen]);

  const close = () => {
    setIsOpen(false);
    triggerRef.current?.focus();
  };

  const select = (value: string) => {
    onSelect(value);
    close();
  };

  const handleKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if (!isOpen || isComposingKeyEvent(event.nativeEvent)) return;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      close();
    } else if (event.key === "Enter" && event.target === searchRef.current) {
      event.preventDefault();
      if (matches.length > 0) select(matches[0].value);
    } else if (event.key === "Tab") {
      setIsOpen(false);
    } else {
      moveOptionFocus(event);
    }
  };

  return (
    <div className="relative" ref={containerRef} onKeyDown={handleKeyDown}>
      <button
        type="button"
        ref={triggerRef}
        aria-haspopup="listbox"
        aria-expanded={isOpen}
        aria-controls={isOpen ? listId : undefined}
        aria-label={label ? `${label}: ${selectedLabel}` : undefined}
        aria-labelledby={
          !label && settingLabelId ? `${settingLabelId} ${valueId}` : undefined
        }
        onClick={() => setIsOpen(!isOpen)}
        disabled={disabled}
        className={`flex items-center transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-logo-primary disabled:cursor-not-allowed disabled:opacity-50 ${buttonClassName}`}
      >
        {icon}
        <span id={valueId} className="truncate">
          {selectedLabel}
        </span>
        <ChevronDown
          aria-hidden="true"
          className={`h-4 w-4 shrink-0 transition-transform duration-200 ${isOpen ? "rotate-180" : ""}`}
        />
      </button>

      {isOpen && !disabled && (
        <div
          className={`absolute top-full z-50 mt-1 overflow-hidden rounded-md border border-mid-gray/80 bg-background shadow-lg ${menuClassName}`}
        >
          <div className="border-b border-mid-gray/40 p-2">
            <input
              ref={searchRef}
              type="text"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              aria-label={searchPlaceholder}
              aria-controls={listId}
              placeholder={searchPlaceholder}
              className="w-full rounded-md border border-mid-gray/40 bg-mid-gray/10 px-2 py-1 text-sm focus:border-logo-primary focus:outline-none focus:ring-1 focus:ring-logo-primary"
            />
          </div>
          <div
            id={listId}
            role="listbox"
            aria-label={label}
            aria-labelledby={label ? undefined : settingLabelId}
            className="max-h-48 overflow-y-auto"
          >
            {matches.map(({ value, label: optionLabel }) => (
              <button
                key={value}
                type="button"
                role="option"
                aria-selected={selectedValue === value}
                tabIndex={-1}
                onClick={() => select(value)}
                className={`w-full px-3 py-1.5 text-start text-sm transition-colors hover:bg-logo-primary/10 focus:bg-logo-primary/10 focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-logo-primary ${
                  selectedValue === value
                    ? "bg-logo-primary/20 font-semibold"
                    : ""
                }`}
              >
                {optionLabel}
              </button>
            ))}
          </div>
          <p role="status" className="text-center text-sm text-text/60">
            {matches.length === 0 && (
              <span className="block px-3 py-2">{noResults}</span>
            )}
          </p>
        </div>
      )}
    </div>
  );
};
