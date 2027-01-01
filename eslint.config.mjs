import next from "@next/eslint-plugin-next";
import hooks from "eslint-plugin-react-hooks";
import ts from "typescript-eslint";
export default ts.config(
  { ignores: ["**/node_modules", "**/.next", "**/target", ".data", "**/next-env.d.ts", "apps/web/public", "**/test-results"] },
  {
    files: ["apps/web/**/*.{ts,tsx}"], extends: [ts.configs.strict], plugins: { "react-hooks": hooks, "@next/next": next },
    rules: {
      "react-hooks/rules-of-hooks": "error", "react-hooks/exhaustive-deps": "error", ...next.configs.recommended.rules, ...next.configs["core-web-vitals"].rules,
      "@typescript-eslint/no-explicit-any": "error", "no-eval": "error", "no-implied-eval": "error", "no-console": "error",
      // Copies of plain objects are made before a key is removed.
      "@typescript-eslint/no-dynamic-delete": "off",
      // Pictures come from the API through signed or public addresses and are already the right size.
      "@next/next/no-img-element": "off",
    },
    settings: { next: { rootDir: "apps/web" } },
  },
);
