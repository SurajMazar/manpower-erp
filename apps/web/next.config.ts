import type { NextConfig } from "next";

const api = process.env.API_URL ?? "http://127.0.0.1:3210";
const config: NextConfig = {
  output: "standalone",
  poweredByHeader: false,
  reactStrictMode: true,
  outputFileTracingRoot: new URL("../../", import.meta.url).pathname,
  // The browser only ever talks to this origin. That keeps the session cookie first-party.
  async rewrites() { return [{ source: "/api/:path*", destination: `${api}/api/:path*` }]; },
  experimental: { proxyClientMaxBodySize: "27mb" },
};
export default config;
