import { createContext, useContext } from "react";

/** Id of the visible title of the setting a control belongs to. */
export const SettingLabelContext = createContext<string | undefined>(undefined);

export const useSettingLabelId = () => useContext(SettingLabelContext);
