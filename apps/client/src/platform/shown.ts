// Whether the place a component is in is shown (#3109): false in a tab's panel that is mounted but hidden,
// true everywhere else. A part that works on a timer or asks again on a return reads it.
import { createContext, useContext } from "react";

export const ShownContext = createContext(true);
export const useShown = (): boolean => useContext(ShownContext);
