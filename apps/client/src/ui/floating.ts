// The shadow of a surface that floats (#2381, R-ELEV-2): a menu is at level 2, a dialog at level 3.
import type { ViewStyle } from "react-native";
import type { AppTheme } from "../theme/buildTheme";
import { elevation } from "../theme/tokens.generated";

export function floatingShadow(theme: AppTheme, level: 2 | 3): ViewStyle {
  const { offsetY, blur, alpha } = elevation.levels[level].shadow;
  return { shadowColor: theme.colors.shadow, shadowOffset: { width: 0, height: offsetY }, shadowRadius: blur, shadowOpacity: theme.dark ? alpha.dark : alpha.light };
}
