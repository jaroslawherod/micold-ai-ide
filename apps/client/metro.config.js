// Metro for the web client: Expo's defaults, plus one resolver rule (#2377, research R2).
// `lowlight`'s only export is an index that also re-exports its `all` and `common` grammar sets, and
// Metro does not drop unused exports, so `import { createLowlight } from "lowlight"` would bundle all
// of highlight.js's grammars (+300 KB gzip). The rule points `lowlight` at the module that defines
// `createLowlight` alone; the 14 grammars the client registers are imported one by one.
const path = require("path");
const { getDefaultConfig } = require("expo/metro-config");

const config = getDefaultConfig(__dirname);
const lowlightCore = path.join(path.dirname(require.resolve("lowlight")), "lib", "index.js");

config.resolver.resolveRequest = (context, moduleName, platform) =>
  moduleName === "lowlight" ? { type: "sourceFile", filePath: lowlightCore } : context.resolveRequest(context, moduleName, platform);

module.exports = config;
