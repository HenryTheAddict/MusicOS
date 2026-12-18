import { readFile } from "node:fs/promises";
import { createServer } from "node:http";

const site = new URL("../../../website/", import.meta.url);
const contentTypes = {
  html: "text/html", css: "text/css", js: "text/javascript",
  png: "image/png", svg: "image/svg+xml", ttf: "font/ttf",
};

export async function serveWebsite() {
  const server = createServer(async (request, response) => {
    const file = new URL(request.url === "/" ? "index.html" : `.${request.url ?? "/"}`, site);
    const extension = file.pathname.split(".").at(-1);
    if (!file.href.startsWith(site.href) || !Object.hasOwn(contentTypes, extension)) {
      response.writeHead(404).end();
      return;
    }
    try {
      const body = await readFile(file);
      response.writeHead(200, { "Content-Type": contentTypes[extension], "Content-Length": body.length }).end(body);
    } catch {
      response.writeHead(404).end();
    }
  });
  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", resolve);
  });
  return {
    url: `http://127.0.0.1:${server.address().port}/`,
    close: () => new Promise((resolve, reject) => server.close(error => error ? reject(error) : resolve())),
  };
}
