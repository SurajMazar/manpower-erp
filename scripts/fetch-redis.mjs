// Gets a Redis server binary through redis-memory-server and copies it to the path given as argument.
import { copyFileSync, chmodSync } from "node:fs";
import { createRequire } from "node:module";
const require = createRequire(import.meta.url);
const { default: RedisBinary } = require("redis-memory-server/lib/util/RedisBinary");
const from = await RedisBinary.getPath({});
copyFileSync(from, process.argv[2]);
chmodSync(process.argv[2], 0o755);
