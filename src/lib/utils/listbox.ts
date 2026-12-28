import type { KeyboardEvent } from "react";

const OPTION_SELECTOR = '[role="option"]:not(:disabled)';

const nextIndex = (key: string, current: number, count: number) => {
  switch (key) {
    case "ArrowDown":
      return Math.min(current + 1, count - 1);
    case "ArrowUp":
      return current < 0 ? count - 1 : Math.max(current - 1, 0);
    case "Home":
      return 0;
    case "End":
      return count - 1;
    default:
      return undefined;
  }
};

/** Moves the focus between the options of a list. Returns whether it did. */
export const moveOptionFocus = (event: KeyboardEvent<HTMLElement>): boolean => {
  const target = event.target as HTMLElement;
  // Home and End move the caret of a search field.
  const inField = target instanceof HTMLInputElement;
  if (inField && (event.key === "Home" || event.key === "End")) return false;

  const options = Array.from(
    event.currentTarget.querySelectorAll<HTMLElement>(OPTION_SELECTOR),
  );
  const index = nextIndex(event.key, options.indexOf(target), options.length);
  if (index === undefined || options.length === 0) return false;
  event.preventDefault();
  options[index].focus();
  return true;
};
