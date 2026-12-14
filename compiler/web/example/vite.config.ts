import { defineConfig } from "vite";

export default defineConfig({
  server: { fs: { allow: [new URL("..", import.meta.url).pathname] } },
});
