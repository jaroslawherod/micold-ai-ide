// Design-token lint (#2381 M4, docs/development/ui-design-rules.md): radii, spacing and type come from
// the generated tokens, never from a literal. Scales are read from src/theme/tokens.generated.ts, so
// a token change needs no edit here. Existing violations are baselined in eslint-suppressions.json.
const fs = require("fs");
const path = require("path");

const tokensSource = fs.readFileSync(path.join(__dirname, "../src/theme/tokens.generated.ts"), "utf8");

// The numeric values of `export const <name> = { key: 12, ... }` (a flat object of numbers).
function scale(name) {
  const block = new RegExp(`export const ${name} = \\{([^}]*)\\}`).exec(tokensSource);
  if (!block) throw new Error(`design-tokens lint: ${name} not found in tokens.generated.ts`);
  return [...block[1].matchAll(/:\s*(\d+)/g)].map((m) => Number(m[1]));
}

const RULES_DOC = "docs/development/ui-design-rules.md";
const SHAPES = scale("shape");
const SPACINGS = scale("spacing");

const RADIUS_KEY = /^border(Top|Bottom)?(Start|End|Left|Right)?Radius$/;
const SPACING_KEY = /^(padding|margin)(Top|Bottom|Start|End|Left|Right|Horizontal|Vertical|Block|Inline)?$|^(gap|rowGap|columnGap)$|^(inset|top|bottom|start|end)$/;
const TYPE_KEY = /^(fontSize|lineHeight|letterSpacing|fontWeight|fontFamily)$/;

function keyName(prop) {
  if (prop.computed) return null;
  if (prop.key.type === "Identifier") return prop.key.name;
  if (prop.key.type === "Literal") return String(prop.key.value);
  return null;
}

function numberValue(node) {
  if (node.type === "Literal" && typeof node.value === "number") return node.value;
  if (node.type === "UnaryExpression" && node.operator === "-" && node.argument.type === "Literal" && typeof node.argument.value === "number") {
    return -node.argument.value;
  }
  return null;
}

// A rule over `Property` nodes: `check(key, valueNode)` returns a message or null.
function propertyRule(description, check) {
  return {
    meta: { type: "problem", docs: { description }, schema: [] },
    create(context) {
      return {
        Property(node) {
          const key = keyName(node);
          if (key === null) return;
          const message = check(key, node.value);
          if (message) context.report({ node: node.value, message: `${message} (${RULES_DOC})` });
        },
      };
    },
  };
}

module.exports = {
  rules: {
    "no-raw-radius": propertyRule("corner radii come from the shape tokens", (key, value) => {
      if (!RADIUS_KEY.test(key)) return null;
      const n = numberValue(value);
      if (n === null || n === 0 || SHAPES.includes(n)) return null;
      return `Raw radius ${n}: use shape.small/medium/large/full from the theme tokens (R-SHAPE-1).`;
    }),
    "no-raw-spacing": propertyRule("padding, margin and gap come from the spacing scale", (key, value) => {
      if (!SPACING_KEY.test(key)) return null;
      const n = numberValue(value);
      if (n === null || n === 0 || SPACINGS.includes(n)) return null;
      return `Off-scale spacing ${n}: use spacing.xs/sm/md/lg/xl (${SPACINGS.join("/")}) (R-SPACE-1).`;
    }),
    "no-raw-type": propertyRule("font size, line height, weight and family come from AppText roles", (key, value) => {
      if (!TYPE_KEY.test(key)) return null;
      if (value.type !== "Literal") return null;
      return `Raw ${key}: use an AppText role (or a type-scale role) instead of a literal (R-TYPE-1).`;
    }),
  },
};
