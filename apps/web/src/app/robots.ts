import type { MetadataRoute } from "next";
export const dynamic = "force-dynamic";
export default function robots(): MetadataRoute.Robots { return { rules: { userAgent: "*", allow: "/", disallow: ["/app", "/portal", "/api", "/login"] }, sitemap: `${process.env.PUBLIC_URL ?? "http://localhost:3220"}/sitemap.xml` }; }
