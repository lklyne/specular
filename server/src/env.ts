import type { LiveRoom } from "./live-room";

/** Worker bindings, declared once and shared across the worker's modules. */
export interface Env {
  DB: D1Database;
  ASSETS: R2Bucket;
  /** The web viewer's static files (`web/`), served for every other path. */
  WEB?: Fetcher;
  /** One live room per shared canvas, named by its doc id. */
  LIVE_ROOM: DurableObjectNamespace<LiveRoom>;
  BETTER_AUTH_SECRET: string;
  BETTER_AUTH_URL: string;
  /**
   * Other addresses this server answers on, comma-separated, whose origin
   * owner requests may carry: the host it moved from.
   */
  OTHER_ORIGINS?: string;
  /**
   * The origin live HTML pages are served from (`sites.ts`): a host of its
   * own, so their scripts never share the viewer's origin or cookies. No
   * sites are served without it.
   */
  SITES_ORIGIN?: string;
}
