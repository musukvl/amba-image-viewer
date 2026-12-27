import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react(), {
    name: "local-react-refresh",
    apply: "serve",
    // The local React refresh preamble is inline. Packaged scripts are external.
    transformIndexHtml(html) {
      return html.replace("script-src 'self'", "script-src 'self' 'unsafe-inline'");
    },
  }],
  base: "./",
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
});
