import { useLayoutEffect, useRef, type RefObject } from "react";

/**
 * Gives the focus back to a control that was disabled while its value was
 * being saved: the browser drops the focus of a disabled element.
 */
export const useKeepFocus = (
  ref: RefObject<HTMLElement | null>,
  disabled: boolean,
) => {
  const hadFocusRef = useRef(false);

  useLayoutEffect(() => {
    if (disabled) {
      hadFocusRef.current = document.activeElement === ref.current;
      return;
    }
    const isFocusFree =
      !document.activeElement || document.activeElement === document.body;
    if (hadFocusRef.current && isFocusFree) ref.current?.focus();
    hadFocusRef.current = false;
  }, [disabled, ref]);
};
