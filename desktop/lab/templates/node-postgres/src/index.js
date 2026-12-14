import { createServer } from "node:http";
import { version } from "./db.js";

const port = Number(process.env.PORT ?? 3000);

// http://localhost:3000/ : the app, and the database it reaches.
createServer(async (_request, response) => {
  try {
    const answer = `Hello from {{name}}! ${await version()}\n`;
    response.writeHead(200, { "content-type": "text/plain; charset=utf-8" });
    response.end(answer);
  } catch (error) {
    response.writeHead(503, { "content-type": "text/plain; charset=utf-8" });
    response.end(`The database did not answer: ${error.message}\n`);
  }
}).listen(port, () => console.log(`{{name}} on http://localhost:${port}`));
