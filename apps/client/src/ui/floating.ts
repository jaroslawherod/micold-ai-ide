// The shadow of a surface that floats (#2381, R-ELEV-2): a menu is at level 2, a dialog at level 3.
import type { ViewStyle } from "react-native";
import type { AppTheme } from "../theme/buildTheme";
import { elevation } from "../theme/tokens.generated";

export function floatingShadow(theme: AppTheme, level: 2 | 3): ViewStyle {
  const { offsetY, blur, alpha } = elevation.levels[level].shadow;
  return { shadowColor: theme.colors.shadow, shadowOffset: { width: 0, height: offsetY }, shadowRadius: blur, shadowOpacity: theme.dark ? alpha.dark : alpha.light };
}

/** For the wrapper of a Paper Menu: Paper opens one that ends at its button from a wrapper shifted right
 * by half its width, which would widen the page for those frames (#3307, #3439). It places the menu in
 * window coordinates anyway. React Native's types have no `fixed`; react-native-web does. */
export const FIXED = { position: "fixed" } as unknown as ViewStyle;
