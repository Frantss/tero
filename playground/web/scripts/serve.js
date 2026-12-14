import { join, normalize } from "node:path";

const distribution = join(import.meta.dir, "../dist");
const port = Number(process.env.PORT ?? 4173);

Bun.serve({
  port,
  async fetch(request) {
    const path = new URL(request.url).pathname;
    const relative = normalize(path === "/" ? "/index.html" : path);
    const file = Bun.file(join(distribution, relative));
    return (await file.exists()) ? new Response(file) : new Response("not found", { status: 404 });
  },
});

console.log(`Tero playground: http://localhost:${port}`);