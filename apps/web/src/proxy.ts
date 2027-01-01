import { NextResponse, type NextRequest } from "next/server";

/** Sets a content security policy with a fresh nonce for every page. Scripts without it do not run. */
export function proxy(request: NextRequest): NextResponse {
  const nonce = btoa(crypto.randomUUID());
  const dev = process.env.NODE_ENV === "development";
  const captcha = process.env.CAPTCHA_ORIGIN ?? "";
  const csp = [
    "default-src 'self'",
    `script-src 'self' 'nonce-${nonce}' 'strict-dynamic' 'wasm-unsafe-eval'${dev ? " 'unsafe-eval'" : ""}`,
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' blob: data:",
    "font-src 'self'",
    // The optional voice model is fetched from its public repository when someone switches the voice on.
    `connect-src 'self' https://huggingface.co https://*.hf.co${dev ? " ws:" : ""}`,
    "worker-src 'self' blob:",
    "media-src 'self' blob:",
    `frame-src 'self' blob: ${captcha}`.trim(),
    "object-src 'none'", "base-uri 'none'", "form-action 'self'", "frame-ancestors 'self'",
  ].join("; ");
  const headers = new Headers(request.headers);
  headers.set("x-nonce", nonce);
  headers.set("content-security-policy", csp);
  const res = NextResponse.next({ request: { headers } });
  res.headers.set("content-security-policy", csp);
  res.headers.set("x-content-type-options", "nosniff");
  res.headers.set("referrer-policy", "strict-origin-when-cross-origin");
  res.headers.set("permissions-policy", "camera=(self), microphone=(), geolocation=(), payment=()");
  if (!dev) res.headers.set("strict-transport-security", "max-age=63072000; includeSubDomains");
  return res;
}
export const config = { matcher: [{ source: "/((?!api/|_next/static|_next/image|favicon.ico|icon.svg|sounds/|voice/).*)" }] };
