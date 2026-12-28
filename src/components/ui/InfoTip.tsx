import React, { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Info } from "lucide-react";
import { Tooltip } from "./Tooltip";

interface InfoTipProps {
  text: string;
  position?: "top" | "bottom";
}

export const InfoTip: React.FC<InfoTipProps> = ({ text, position = "top" }) => {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const tooltipId = useId();

  useEffect(() => {
    if (!open) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    const handleClickOutside = (event: MouseEvent) => {
      if (!buttonRef.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener("keydown", handleKeyDown);
    document.addEventListener("mousedown", handleClickOutside);
    return () => {
      document.removeEventListener("keydown", handleKeyDown);
      document.removeEventListener("mousedown", handleClickOutside);
    };
  }, [open]);

  return (
    <>
      <button
        type="button"
        ref={buttonRef}
        aria-label={t("common.moreInformation")}
        aria-describedby={open ? tooltipId : undefined}
        className="shrink-0 cursor-help rounded-full text-text/60 transition-colors duration-200 hover:text-accent-text focus:outline-none focus-visible:ring-2 focus-visible:ring-logo-primary"
        onMouseEnter={() => setOpen(true)}
        onMouseLeave={() => setOpen(false)}
        onFocus={() => setOpen(true)}
        onBlur={() => setOpen(false)}
        onClick={() => setOpen(true)}
      >
        <Info className="h-4 w-4" aria-hidden="true" />
      </button>
      {open && (
        <Tooltip targetRef={buttonRef} position={position} id={tooltipId}>
          <p className="text-sm text-center leading-relaxed">{text}</p>
        </Tooltip>
      )}
    </>
  );
};
