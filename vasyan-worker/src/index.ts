import { authenticateRequest, handleAuthRequest } from "./auth";
import { handleCatalogRequest } from "./catalog";
import { errorResponse, jsonResponse, noContentResponse } from "./http";
import { handleLibraryRequest } from "./library";
import { handleLyricsRequest } from "./lyrics";
import { handleRecommendationsRequest } from "./recommendations";
import { handleStreamProxyRequest } from "./streamProxy";
import type { Env, RequestContext } from "./types";

function routeNeedsAuth(method: string, pathname: string): boolean {
  if (pathname === "/v1/me" || pathname.startsWith("/v1/me/")) return true;
  if (pathname === "/v1/auth/me" || pathname === "/v1/users/me") return true;
  if (method === "POST" && pathname === "/v1/stream/loudness") return true;
  if (method === "GET" && pathname.startsWith("/v1/catalog/tracks/")) return true;
  return false;
}

export default {
  async fetch(request: Request, env: Env, ctx: ExecutionContext): Promise<Response> {
    const requestId =
      request.headers.get("x-request-id")?.trim() || crypto.randomUUID();
    const method = request.method.toUpperCase();

    if (method === "OPTIONS") {
      return noContentResponse(requestId);
    }

    try {
      const url = new URL(request.url);
      if (method === "GET" && (url.pathname === "/" || url.pathname === "/health")) {
        return jsonResponse({ ok: true, service: "vasyan-worker", playbackSnapshots: true }, requestId);
      }

      const user = routeNeedsAuth(method, url.pathname)
        ? await authenticateRequest(request, env)
        : null;
      const reqCtx: RequestContext = {
        request,
        env,
        ctx,
        url,
        requestId,
        user,
        userId: user?.id ?? null,
      };

      const handlers = [
        handleAuthRequest,
        handleRecommendationsRequest,
        handleLibraryRequest,
        handleCatalogRequest,
        handleLyricsRequest,
        handleStreamProxyRequest,
      ];

      for (const handler of handlers) {
        const res = await handler(reqCtx);
        if (res) return res;
      }

      if (method === "GET" && url.pathname === "/v1/me/library/artists") {
        if (!reqCtx.userId) {
          return errorResponse(401, "Unauthorized.", requestId, "UNAUTHORIZED");
        }
        return jsonResponse({ items: [], nextCursor: null }, requestId);
      }
      if (method === "GET" && /^\/v1\/tracks\/[^/]+\/ambient$/.test(url.pathname)) {
        return jsonResponse({ ambient: null }, requestId);
      }
      if (method === "POST" && url.pathname === "/v1/presence/heartbeat") {
        return noContentResponse(requestId);
      }

      return errorResponse(404, "Endpoint not found.", requestId, "NOT_FOUND");
    } catch (err) {
      console.error("[vasyan-worker] unhandled error", requestId, err);
      return errorResponse(500, "Internal server error.", requestId, "INTERNAL_ERROR");
    }
  },
};
